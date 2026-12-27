//! Downtown Boulder Station: a parking garage over the hall for gates 1 to 4,
//! with a glass lobby at the corner of 14th and Walnut Streets.

use std::f32::consts::{PI, TAU};

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::{TileId, project};
use rtd_core::world::{Building, Prop, PropKind, TURN_LEFT};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;

use crate::clocks::{Shape, Style};
use crate::glyphs;
use crate::kit::{Builder, Color, Frame, Rng, Skin, WHITE, rgb, skip};
use crate::palette::{Font, Ink, Lamp, Logo, Palette, Text};
use crate::props::regulatory::{self, Regulatory};
use crate::props::{Item, Site};
use crate::trees::Species;

/// The model's axes: x across 14th Street to the east, and y up the street.
const ORIGIN: Vec2 = Vec2::new(-23650.0, 29400.0);
const EAST: Vec2 = Vec2::new(0.9691, 0.2467);
const NORTH: Vec2 = Vec2::new(-0.2467, 0.9691);

/// Crosswalks of red pavers over 14th Street: west, east, south, and north edges.
const PAVERS: [[f64; 4]; 3] = [
    [0.4, 13.8, -72.0, -68.9],
    [0.4, 13.8, -29.5, -25.7],
    [0.4, 13.8, 15.7, 19.0],
];

const HATCHED: [f64; 4] = [42.2, 52.8, -71.8, -68.6];
/// Walk across the way into the hall.
const WAY_IN_WALK: [f64; 4] = [45.4, 56.0, 17.5, 20.0];

/// Curbs painted yellow, with the pavement at the left.
const YELLOW_CURBS: [&[[f32; 2]]; 2] = [
    &[
        [15.9, 8.4],
        [15.0, 9.6],
        [14.2, 11.0],
        [13.8, 12.5],
        [13.7, 14.0],
        [14.0, 15.7],
        [14.6, 17.6],
        [15.9, 19.2],
    ],
    &[[43.0, -66.0], [42.6, -69.0], [41.8, -71.0]],
];

/// Joints in the concrete of 14th Street: west and east ends, south and north
/// ends, and the lines between lanes.
const SLAB: [f64; 4] = [0.2, 16.3, -67.2, 15.2];
const SLAB_NORTH: f64 = 12.0;
const SLAB_LENGTH: f64 = 3.04;
const LANES: [f64; 4] = [3.6, 7.3, 10.9, 14.3];

/// Elevation of 14th Street in the middle of the block.  The street climbs
/// toward Walnut Street, and the garage's levels do not.
const STREET: f32 = 1627.45;

const WEST: f32 = 20.3;
const EAST_WALL: f32 = 57.4;
const SOUTH: f32 = -63.7;
const NORTH_WALL: f32 = 13.3;

/// Height of the clock on the stair tower.
const DIAL: f32 = 13.55;

/// Openings of the parking levels, from the sill to the lintel.
const OPEN: [[f32; 2]; 2] = [[5.65, 6.7], [8.6, 9.65]];
const TOP: f32 = 11.45;
/// Floor and ceiling of each parking deck.
const DECKS: [[f32; 2]; 3] = [[4.75, 5.0], [7.7, 7.95], [10.6, 10.9]];
/// Under the wall along the streets, and over the way in from Walnut Street.
const ARCADE: f32 = 3.75;
const WAY_IN: f32 = 4.8;
/// Bus lane through the south wall and the north wall.
const EXIT: [f32; 2] = [41.0, 52.4];
const ENTRANCE: [f32; 2] = [44.4, 56.6];

/// Glass front of the lobby, from the blank wall on Walnut Street to the tower.
const LOBBY: [[f32; 2]; 7] = [
    [34.4, 8.8],
    [26.9, 8.8],
    [23.7, 5.5],
    [23.7, 1.5],
    [26.4, -1.4],
    [23.7, -3.9],
    [23.7, -5.8],
];
const CEILING: f32 = 6.65;

/// Piers of the arcade along 14th Street, from north to south.
const PIERS: [f32; 7] = [2.4, -20.6, -28.6, -36.6, -44.6, -52.6, -59.9];

const TOWER: [f32; 2] = [-5.7, -12.3];

const GLOBES: [[f32; 2]; 8] = [
    [17.7, 4.8],
    [17.8, -13.7],
    [18.1, -39.2],
    [18.0, -57.0],
    [32.4, 16.1],
    [-0.1, 4.0],
    [-0.1, -14.0],
    [-0.4, -28.4],
];
const TREES: [[f32; 2]; 11] = [
    [15.6, -6.4],
    [16.9, -31.2],
    [16.9, -48.6],
    [16.9, -64.4],
    [29.0, 16.8],
    [37.5, 16.8],
    [-0.6, 7.8],
    [-0.6, -0.6],
    [-0.6, -9.6],
    [-0.6, -18.6],
    [0.0, -41.0],
];
/// Benches which face the street.
const BENCHES: [[f32; 2]; 10] = [
    [17.6, 0.4],
    [17.7, -17.8],
    [17.7, -20.4],
    [17.7, -43.0],
    [17.7, -45.6],
    [17.4, -60.2],
    [17.3, -62.6],
    [39.4, -14.0],
    [39.4, -34.0],
    [39.4, -52.0],
];
/// Hanging signs of gates 1 to 4.
const GATES: [[f32; 2]; 4] = [[43.4, -2.9], [41.4, -21.6], [41.5, -42.0], [40.7, -62.4]];

/// Columns between gates 1 to 4 and the arcade, from north to south.
const COLUMNS: [f32; 8] = [-14.6, -22.5, -29.9, -36.4, -42.9, -49.2, -55.6, -62.4];
const COLUMN: f32 = 38.2;

/// Offices and the operators' break room between the arcade and the gates.
const BLOCK: [[f32; 2]; 6] = [
    [23.7, -9.0],
    [23.7, -14.2],
    [27.1, -14.2],
    [27.1, -30.2],
    [34.2, -30.2],
    [34.2, -9.0],
];

const TEAL: Color = rgb(0x3b8e90);
const RAIL: Color = rgb(0x5f9fb4);

fn plan(world: Vec2) -> Vec2 {
    let d = world - ORIGIN;
    Vec2::new(d.dot(EAST), d.dot(NORTH))
}

fn world(p: [f32; 2]) -> Vec2 {
    ORIGIN + EAST * p[0] + NORTH * p[1]
}

pub(super) fn covers(b: &Building) -> bool {
    b.name.as_deref() == Some("Downtown Boulder Station")
}

/// Whether the model has what the map put in front of the station.
pub(crate) fn replaces(p: &Prop) -> bool {
    let q = plan(Vec2::new(p.pos[0], p.pos[1]));
    let known = matches!(
        p.kind,
        PropKind::Tree { .. } | PropKind::Bench | PropKind::StreetLight
    );
    known && (-2.5..60.0).contains(&q.x) && (-67.5..18.6).contains(&q.y)
}

/// Whether a gate's letter hangs on a lamp or below the ceiling.
pub(super) fn has_sign(at: Vec2) -> bool {
    let q = plan(at);
    let near = |g: &[f32; 2]| Vec2::from(*g).distance(q) < 2.0;
    GLOBES[..5].iter().any(near) || GATES.iter().any(|g| Vec2::from(*g).distance(q) < 4.0)
}

/// Faces down at a point of a wall.
fn down(f: &Frame, u: f32, v: f32, d: f32) -> Frame {
    crate::facades::shelf_down(&f.moved(0.0, 0.0, d), u, v)
}

fn below(o: Vec3) -> Frame {
    Frame {
        o,
        r: Vec3::X,
        up: -Vec3::Y,
        n: -Vec3::Z,
    }
}

struct Model<'a> {
    palette: &'a Palette,
    /// The model's origin in the frame of the tile.
    at: Vec3,
    brick: Skin,
    stone: Skin,
    teal: Skin,
    rail: Skin,
    fine: bool,
}

impl Model<'_> {
    fn point(&self, u: f32, v: f32, z: f32) -> Vec3 {
        self.at + (EAST * u + NORTH * v).extend(z)
    }

    /// A wall seen with `a` at the left, and the length.
    fn wall(&self, a: [f32; 2], b: [f32; 2]) -> (Frame, f32) {
        let [p, q] = [a, b].map(|p| self.point(p[0], p[1], 0.0));
        (Frame::wall(p, q), p.distance(q))
    }

    /// A level rectangle; `r` holds the west, south, east, and north sides.
    fn level(&self, b: &mut Builder, s: Skin, r: [f32; 4], z: f32, up: bool) {
        let [w, s0, e, n] = r;
        let mut q = [[w, s0], [e, s0], [e, n], [w, n]].map(|p| self.point(p[0], p[1], z));
        if !up {
            q.reverse();
        }
        b.quad(s, q);
    }

    /// Brick between a stone sill and a stone cap.
    fn spandrel(&self, b: &mut Builder, f: &Frame, u: [f32; 2], v: [f32; 2]) {
        let [u0, u1] = u;
        let [v0, v1] = v;
        b.bar(self.brick, f, u0, u1, v0, v1, -0.35, 0.0, skip::CAPS);
        for [lo, hi] in [[v0, v0 + 0.24], [v1 - 0.22, v1]] {
            b.bar(self.stone, f, u0, u1, lo, hi, -0.38, 0.06, 0);
        }
        // Blocks of stone in the bands, over every other bay.
        let n = ((u1 - u0) / 8.1).round().max(1.0);
        for i in 0..n as usize {
            let c = u0 + (u1 - u0) * (i as f32 + 0.5) / n;
            if u1 - u0 > 6.0 {
                b.bar(self.stone, f, c - 0.3, c + 0.3, v0, v0 + 0.36, 0.0, 0.08, 0);
            }
        }
        if v1 - v0 < 1.4 {
            return;
        }
        // Squares of four teal tiles.
        let n = ((u1 - u0) / 4.05).round().max(1.0);
        for i in 0..n as usize {
            let c = u0 + (u1 - u0) * (i as f32 + 0.5) / n;
            let m = (v0 + v1) / 2.0 + 0.05;
            let s = if i % 2 == 0 { 0.19 } else { 0.13 };
            b.rect(self.teal, f, c - s, c + s, m - s, m + s, 0.012);
            if self.fine {
                let dark = Skin::from(self.palette.void);
                b.rect(dark, f, c - 0.006, c + 0.006, m - s, m + s, 0.014);
                b.rect(dark, f, c - s, c + s, m - 0.006, m + 0.006, 0.014);
            }
        }
    }

    /// Two pipes above a sill.
    fn railing(&self, b: &mut Builder, f: &Frame, u: [f32; 2], v: f32, d: f32) {
        let sides = if self.fine { 6 } else { 3 };
        for up in [0.2, 0.42] {
            let r = 0.032;
            b.tube(
                self.rail,
                f.at(u[0], v + up, d),
                f.at(u[1], v + up, d),
                r,
                r,
                sides,
                false,
            );
        }
        if self.fine {
            let n = ((u[1] - u[0]) / 2.0).ceil().max(1.0) as usize;
            for i in 0..=n {
                let x = u[0] + (u[1] - u[0]) * i as f32 / n as f32;
                b.bar(
                    self.rail,
                    f,
                    x - 0.025,
                    x + 0.025,
                    v,
                    v + 0.42,
                    d - 0.02,
                    d + 0.02,
                    skip::CAPS,
                );
            }
        }
    }

    /// The parking levels along a stretch of wall.  The lowest one hangs down
    /// to `under`, and is missing above the lobby.
    fn levels(&self, b: &mut Builder, f: &Frame, u: [f32; 2], under: Option<f32>) {
        let [u0, u1] = u;
        let n = ((u1 - u0) / 4.05).round().max(1.0) as usize;
        let piers = |b: &mut Builder, v: [f32; 2]| {
            for i in 0..=n {
                let c = u0 + (u1 - u0) * i as f32 / n as f32;
                let (l, r) = ((c - 0.2).max(u0), (c + 0.2).min(u1));
                b.bar(self.stone, f, l, r, v[0], v[1], -0.42, 0.03, skip::CAPS);
            }
        };
        if let Some(under) = under {
            self.spandrel(b, f, u, [under, OPEN[0][0]]);
            piers(b, OPEN[0]);
            self.railing(b, f, u, OPEN[0][0], 0.1);
        }
        self.spandrel(b, f, u, [OPEN[0][1], OPEN[1][0]]);
        piers(b, OPEN[1]);
        self.railing(b, f, u, OPEN[1][0], -0.12);
        self.spandrel(b, f, u, [OPEN[1][1], TOP]);
        self.railing(b, f, u, TOP, -0.15);
        self.railing(b, f, u, TOP + 0.35, -0.15);
    }

    /// Brick pier with a stone foot, a teal course, and a lamp.
    fn pier(&self, b: &mut Builder, f: &Frame, c: f32, half: f32, z: [f32; 2], depth: f32) {
        let [z0, z1] = z;
        let u = [c - half, c + half];
        b.bar(
            self.brick,
            f,
            u[0],
            u[1],
            z0 - 0.4,
            z1,
            -depth,
            0.0,
            skip::CAPS,
        );
        b.bar(
            self.stone,
            f,
            u[0] - 0.06,
            u[1] + 0.06,
            z0 - 0.4,
            z0 + 0.72,
            -depth - 0.06,
            0.06,
            0,
        );
        b.bar(
            self.teal,
            f,
            u[0] - 0.01,
            u[1] + 0.01,
            z0 + 1.45,
            z0 + 1.62,
            -depth - 0.01,
            0.01,
            0,
        );
        b.bar(
            self.stone,
            f,
            u[0] - 0.02,
            u[1] + 0.02,
            z0 + 2.45,
            z0 + 3.05,
            -depth - 0.02,
            0.02,
            0,
        );
        let p = self.palette;
        b.bar(
            p.painted(rgb(0x1c1e20)),
            f,
            c - 0.16,
            c + 0.16,
            z0 + 2.6,
            z0 + 2.94,
            0.02,
            0.2,
            0,
        );
        b.rect(
            p.lamp(Lamp::Ceiling),
            &down(f, c, z0 + 2.595, 0.11),
            -0.1,
            0.1,
            -0.06,
            0.06,
            0.0,
        );
    }

    /// Teal lattice below the wall over an opening of the arcade.
    fn lattice(&self, b: &mut Builder, f: &Frame, u: [f32; 2], v: [f32; 2]) {
        if !self.fine {
            return;
        }
        let [u0, u1] = u;
        let [v0, v1] = v;
        for [lo, hi] in [[v0, v0 + 0.05], [v1 - 0.05, v1]] {
            b.bar(self.rail, f, u0, u1, lo, hi, -0.2, -0.14, 0);
        }
        let n = ((u1 - u0) / 0.42).round().max(1.0) as usize;
        for i in 0..=n {
            let x = u0 + (u1 - u0) * i as f32 / n as f32;
            b.bar(
                self.rail,
                f,
                x - 0.02,
                x + 0.02,
                v0,
                v1,
                -0.19,
                -0.15,
                skip::CAPS,
            );
            if i % 3 == 1 {
                let m = f.at(x, (v0 + v1) / 2.0, -0.13);
                b.tube(self.rail, m, m + f.n * 0.03, 0.1, 0.1, 10, true);
            }
        }
    }

    /// Teal grid of panes, tall at the doors and square above.
    fn glazing(&self, b: &mut Builder, f: &Frame, len: f32, v: [f32; 2]) {
        let [v0, v1] = v;
        b.rect(self.palette.clear, f, 0.0, len, v0, v1, 0.0);
        let n = (len / 1.15).round().max(1.0) as usize;
        for i in 0..=n {
            let u = len * i as f32 / n as f32;
            let r = if i == 0 || i == n { 0.07 } else { 0.035 };
            b.bar(self.teal, f, u - r, u + r, v0, v1, -0.09, 0.05, skip::CAPS);
        }
        let doors = v0 + 2.45;
        let mut rows = vec![v0 + 0.08, doors, doors + 0.42];
        let above = ((v1 - doors - 0.42) / 0.62).round().max(1.0);
        rows.extend((1..=above as usize).map(|i| {
            let from = doors + 0.42;
            from + (v1 - from) * i as f32 / above
        }));
        for z in rows {
            b.bar(self.teal, f, 0.0, len, z - 0.035, z + 0.035, -0.08, 0.04, 0);
        }
    }
}

fn stands_in(tile: TileId) -> bool {
    TileId::containing(world([38.0, -25.0]).as_dvec2()) == tile
}

/// Walls, glass, piers, and columns on the street level.
pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    if !stands_in(tile) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut add = |a: [f32; 2], e: [f32; 2], radius: f32| {
        let z = [STREET - 1.5, STREET + ARCADE];
        out.push(super::solid(world(a), world(e), radius, z));
    };
    for v in COLUMNS {
        add([COLUMN, v], [COLUMN, v], 0.35);
    }
    for v in PIERS {
        add([WEST + 0.35, v - 0.3], [WEST + 0.35, v + 0.3], 0.35);
    }
    for x in [27.0, 34.0, EXIT[0] - 0.5, EXIT[1] + 0.5] {
        add([x - 0.15, SOUTH + 0.35], [x + 0.15, SOUTH + 0.35], 0.35);
    }
    let rooms = [
        [34.2, -9.0],
        [42.0, -9.0],
        [42.0, 5.5],
        [34.4, 5.5],
        LOBBY[0],
    ];
    for line in [&BLOCK[..], &LOBBY[..], &rooms[..]] {
        for w in line.windows(2) {
            add(w[0], w[1], 0.1);
        }
    }
    for ([w, s], [e, n]) in [
        ([18.7, TOWER[1]], [22.9, TOWER[0]]),
        ([19.8, -66.2], [26.5, -60.4]),
    ] {
        let corners = [[w, s], [e, s], [e, n], [w, n], [w, s]];
        for c in corners.windows(2) {
            add(c[0], c[1], 0.1);
        }
    }
    let [north, south] = [NORTH_WALL - 0.2, SOUTH + 0.2];
    add([34.4, north], [ENTRANCE[0], north], 0.2);
    add([EAST_WALL - 0.2, south], [EAST_WALL - 0.2, north], 0.2);
    add([EXIT[1] + 1.0, south], [EAST_WALL, south], 0.2);
    out
}

pub(super) fn build(site: &mut Site) {
    if !stands_in(site.input.tile.id) {
        return;
    }
    let lib = site.lib;
    let shift = site.origin.truncate().as_vec2();
    let ground = |u: f32, v: f32| site.ground(world([u, v]), STREET) - STREET;
    let corner = ground(24.0, 11.0);
    let west = PIERS.map(|v| ground(19.0, v));
    let tower = ground(18.0, -9.0);
    let north = ground(46.0, 13.0);
    let south = ground(46.0, -64.0);
    let canyon = ground(30.0, -72.0);
    for fine in [true, false] {
        let p = &lib.palette;
        let m = Model {
            palette: p,
            at: (ORIGIN - shift).extend(STREET - site.origin.z as f32),
            brick: Skin::new(Surface::BrickTan.into(), rgb(0xf0c4c8)),
            stone: Skin::new(Surface::Stucco.into(), rgb(0xdbc8be)),
            teal: p.painted(TEAL),
            rail: p.painted(RAIL),
            fine,
        };
        let b = if fine { &mut site.near } else { &mut site.far };
        decks(b, &m);
        streetside(b, &m, &west, tower);
        others(b, &m, [corner, north, south]);
        lobby(b, &m, corner);
        block(b, &m);
        ramp(b, &m, north);
        if fine {
            hall(b, &m);
            plaza(b, &m, canyon);
            let (f, len) = tower_front(&m);
            let hands = Style::Hands {
                reach: 0.6,
                shape: Shape::Bar,
                skin: p.painted(WHITE),
            };
            site.clock(vec![f.moved(len / 2.0, DIAL, 0.08)], hands);
        }
    }
    furnish(site);
    lights(site);
}

fn decks(b: &mut Builder, m: &Model) {
    let concrete = Skin::new(Surface::ConcreteWall.into(), rgb(0xc9c2b4));
    let all = [WEST + 0.1, SOUTH + 0.1, EAST_WALL - 0.1, NORTH_WALL - 0.1];
    // The lobby reaches through the lowest deck.
    let low = [[all[0], all[1], all[2], 3.0], [34.4, 3.0, all[2], all[3]]];
    for r in low {
        m.level(b, concrete.shaded(0.6), r, DECKS[0][0], false);
        m.level(b, concrete, r, DECKS[0][1], true);
    }
    for [under, top] in &DECKS[1..] {
        m.level(b, concrete, all, *under, false);
        m.level(b, concrete, all, *top, true);
    }
    roof(b, m, all);
    m.level(
        b,
        Skin::from(m.palette.paint),
        [all[0], 3.0, 34.4, all[3]],
        CEILING,
        false,
    );
    // A wall behind the cars keeps daylight from shining through the garage.
    let (f, len) = m.wall([40.0, 11.0], [40.0, -50.0]);
    for [lo, hi] in [[5.0, 7.7], [7.95, 10.6]] {
        b.bar(concrete, &f, 0.0, len, lo, hi, -0.3, 0.0, 0);
    }
    if m.fine {
        for z in [7.68, 10.58] {
            for i in 0..9 {
                let v = 9.0 - 8.0 * i as f32;
                let at = below(m.point(28.0, v, z));
                b.rect(
                    m.palette.lamp(Lamp::Ceiling),
                    &at,
                    -0.6,
                    0.6,
                    -0.08,
                    0.08,
                    0.0,
                );
            }
        }
    }
}

/// The open deck: stalls along both walls, and along the wall in the middle.
fn roof(b: &mut Builder, m: &Model, [w, s, e, n]: [f32; 4]) {
    const MIDDLE: f32 = 38.2;
    const STALL: [f32; 2] = [2.75, 5.0];
    let top = DECKS[2][1];
    let pale = Skin::new(Surface::ConcretePanel.into(), rgb(0xfff6e4));
    m.level(b, pale, [w, s, e, n], top + 0.01, true);
    let (f, len) = m.wall([MIDDLE, n - 14.0], [MIDDLE, s + 8.0]);
    b.bar(pale, &f, 0.0, len, top, top + 1.0, -0.2, 0.0, 0);
    if !m.fine {
        return;
    }
    let white = Skin::from(m.palette.paint);
    let count = ((n - s - 20.0) / STALL[0]) as usize;
    for i in 0..=count {
        let v = s + 9.0 + STALL[0] * i as f32;
        for u in [
            w + 0.4,
            MIDDLE - 0.3 - STALL[1],
            MIDDLE + 0.1,
            e - 0.4 - STALL[1],
        ] {
            m.level(
                b,
                white,
                [u, v - 0.05, u + STALL[1], v + 0.05],
                top + 0.02,
                true,
            );
        }
    }
}

/// The front on 14th Street, from Walnut Street to Canyon Boulevard.
fn streetside(b: &mut Builder, m: &Model, ground: &[f32; 7], foot: f32) {
    let (f, _) = m.wall([WEST, NORTH_WALL], [WEST, SOUTH]);
    let u = |v: f32| NORTH_WALL - v;
    m.levels(b, &f, [0.0, u(3.0)], None);
    m.levels(b, &f, [u(3.0), u(TOWER[0])], Some(ARCADE));
    m.levels(b, &f, [u(TOWER[1]), u(-60.4)], Some(ARCADE));
    for (v, z) in PIERS.iter().zip(ground) {
        m.pier(b, &f, u(*v), 0.62, [*z, ARCADE], 0.7);
    }
    let mut from = TOWER[1];
    for to in &PIERS[1..] {
        m.lattice(
            b,
            &f,
            [u(from) + 0.3, u(*to) - 0.62],
            [ARCADE - 0.62, ARCADE],
        );
        from = to - 0.62;
    }
    let sign = [u(1.7), u(TOWER[0]) - 0.1];
    m.lattice(b, &f, sign, [ARCADE - 0.62, ARCADE]);
    let c = f.moved(sign[0] + 1.6, ARCADE - 0.31, -0.1);
    let plate = m.palette.painted(rgb(0xe9e4d6));
    b.bar(plate, &c, -0.5, 0.5, -0.24, 0.24, -0.03, 0.0, 0);
    m.palette
        .logo(b, &c.moved(0.0, 0.0, 0.01), Logo::OlderRed, 0.34);

    // Stairs behind a brick front, with the clock on top.
    let (f, len) = tower_front(m);
    stairs(b, m, &f, len, foot, true);
    for (a, e) in [
        ([22.9, TOWER[0]], [18.7, TOWER[0]]),
        ([18.7, TOWER[1]], [22.9, TOWER[1]]),
    ] {
        let (f, len) = m.wall(a, e);
        b.bar(
            m.brick,
            &f,
            0.0,
            len,
            foot - 0.4,
            14.1,
            -0.3,
            0.0,
            skip::CAPS,
        );
        b.bar(m.stone, &f, 0.0, len, foot - 0.4, foot + 0.72, 0.0, 0.05, 0);
        b.bar(m.teal, &f, 0.0, len, 14.1, 14.2, -0.35, 0.06, 0);
    }
    let (f, len) = m.wall([22.9, TOWER[1]], [22.9, TOWER[0]]);
    b.bar(m.brick, &f, 0.0, len, 10.9, 14.1, -0.3, 0.0, skip::CAPS);
    m.level(
        b,
        Skin::from(Surface::ConcreteWall),
        [18.8, TOWER[1], 22.8, TOWER[0]],
        13.9,
        true,
    );
}

fn tower_front(m: &Model) -> (Frame, f32) {
    m.wall([18.7, TOWER[0]], [18.7, TOWER[1]])
}

/// Front of a stair tower with a wide opening on every floor between two slots.
fn stairs(b: &mut Builder, m: &Model, f: &Frame, len: f32, foot: f32, clock: bool) {
    let mid = len / 2.0;
    let edges = [
        0.0,
        mid - 2.75,
        mid - 2.15,
        mid - 1.4,
        mid + 1.4,
        mid + 2.15,
        mid + 2.75,
        len,
    ];
    let floors = [[4.0, 5.6], [7.2, 9.2], [10.0, 12.0]];
    // Columns between the openings run all the way up.
    for k in [0, 2, 4, 6] {
        b.bar(
            m.brick,
            f,
            edges[k],
            edges[k + 1],
            foot - 0.4,
            14.1,
            -0.4,
            0.0,
            skip::CAPS,
        );
    }
    for (k, wide) in [(1, false), (3, true), (5, false)] {
        let (u0, u1) = (edges[k], edges[k + 1]);
        let mut z = foot - 0.4;
        for (i, [lo, hi]) in floors.into_iter().enumerate() {
            let (lo, hi) = if wide {
                (lo, hi)
            } else {
                (lo + 0.1, hi - 0.25)
            };
            b.bar(m.brick, f, u0, u1, z, lo, -0.3, -0.02, skip::CAPS);
            b.bar(
                m.stone,
                f,
                u0 - 0.04,
                u1 + 0.04,
                lo - 0.2,
                lo,
                -0.34,
                0.04,
                0,
            );
            b.bar(
                m.stone,
                f,
                u0 - 0.04,
                u1 + 0.04,
                hi,
                hi + 0.2,
                -0.34,
                0.04,
                0,
            );
            m.railing(b, f, [u0, u1], lo, -0.1);
            if wide && i == 2 {
                m.lattice(b, &f.moved(0.0, 0.0, 0.1), [u0, u1], [lo + 0.42, lo + 1.0]);
            }
            z = hi;
        }
        b.bar(m.brick, f, u0, u1, z, 14.1, -0.3, -0.02, skip::CAPS);
    }
    // White walls of the stairwell, and the flights.
    let white = Skin::new(m.palette.paint, rgb(0xe8e6de));
    b.rect(white, f, 0.3, len - 0.3, 3.0, 13.0, -2.9);
    if m.fine {
        for (i, z) in [2.6f32, 5.4, 8.2].into_iter().enumerate() {
            let s = if i % 2 == 0 { 1.0 } else { -1.0 };
            for k in 0..9 {
                let (u, v) = (mid + s * (k as f32 * 0.28 - 1.2), z + k as f32 * 0.3);
                b.bar(m.stone, f, u - 0.16, u + 0.16, v, v + 0.05, -2.4, -1.3, 0);
            }
        }
    }
    b.bar(m.stone, f, 0.0, len, foot - 0.4, foot + 0.72, 0.0, 0.05, 0);
    b.bar(m.teal, f, 0.0, len, foot + 1.45, foot + 1.62, 0.0, 0.012, 0);
    b.bar(m.stone, f, 0.0, len, 3.5, 3.75, 0.0, 0.05, 0);
    // The middle steps up.
    b.bar(m.brick, f, 0.9, len - 0.9, 14.1, 14.9, -0.4, 0.0, 0);
    b.bar(m.teal, f, 0.85, len - 0.85, 14.9, 15.02, -0.45, 0.06, 0);
    for u in [[0.0, 0.9], [len - 0.9, len]] {
        b.bar(m.teal, f, u[0], u[1], 14.1, 14.2, -0.45, 0.06, 0);
    }
    if clock {
        face(b, m, &f.moved(mid, DIAL, 0.0));
    }
}

/// Stone disc with white numerals.
fn face(b: &mut Builder, m: &Model, f: &Frame) {
    let p = m.palette;
    let c = f.at(0.0, 0.0, 0.0);
    b.tube(
        p.painted(rgb(0xb4946c)),
        c,
        c + f.n * 0.07,
        0.86,
        0.86,
        32,
        true,
    );
    if m.fine {
        for hour in 1..=12 {
            let (s, c) = (hour as f32 * TAU / 12.0).sin_cos();
            let t = Text::new(Font::Sans, 0.17, WHITE);
            let q = f.moved(s * 0.68, c * 0.68 - 0.085, 0.075);
            p.label(b, &q, &hour.to_string(), &t);
        }
    }
}

/// The walls on Walnut Street, the south side, and the east side.
fn others(b: &mut Builder, m: &Model, [corner, north, south]: [f32; 3]) {
    let (f, len) = m.wall([EAST_WALL, NORTH_WALL], [WEST, NORTH_WALL]);
    let u = |x: f32| EAST_WALL - x;
    m.levels(b, &f, [0.0, u(ENTRANCE[0])], Some(WAY_IN));
    m.levels(b, &f, [u(34.4), len], None);
    // Blank brick, a little higher than the rest.
    let [a, e] = [u(ENTRANCE[0]), u(34.4)];
    b.bar(m.brick, &f, a, e, corner - 0.6, 12.3, -0.4, 0.05, 0);
    b.bar(m.brick, &f, a + 3.2, e, 12.3, 13.0, -0.4, 0.05, 0);
    b.bar(m.stone, &f, a, e, corner - 0.6, corner + 0.72, 0.05, 0.1, 0);
    b.bar(
        m.teal,
        &f,
        a,
        e,
        corner + 1.45,
        corner + 1.62,
        0.05,
        0.062,
        0,
    );
    b.bar(m.stone, &f, a + 3.2, e, 12.92, 13.05, -0.45, 0.1, 0);
    b.bar(m.stone, &f, a, a + 3.2, 12.24, 12.37, -0.45, 0.1, 0);
    m.pier(b, &f, u(ENTRANCE[1]) - 0.4, 0.4, [north, WAY_IN], 0.8);
    // The corner over the lobby stands on one pier.
    m.pier(b, &f, len - 0.62, 0.62, [corner, OPEN[0][1]], 1.24);

    let (f, _) = m.wall([WEST, SOUTH], [EAST_WALL, SOUTH]);
    let u = |x: f32| x - WEST;
    m.levels(b, &f, [u(26.5), u(EAST_WALL)], Some(ARCADE + 0.35));
    for x in [27.0, 34.0, EXIT[0] - 0.5, EXIT[1] + 0.5] {
        m.pier(b, &f, u(x), 0.5, [south, ARCADE + 0.35], 0.7);
    }
    b.bar(
        m.brick,
        &f,
        u(EXIT[1]) + 1.0,
        u(EAST_WALL),
        south - 0.4,
        ARCADE + 0.35,
        -0.35,
        0.0,
        0,
    );

    // The second stair tower, at Canyon Boulevard.
    let (f, len) = m.wall([19.8, -60.4], [19.8, -66.2]);
    stairs(b, m, &f, len, south, false);
    for (a, e) in [
        ([26.5, -60.4], [19.8, -60.4]),
        ([19.8, -66.2], [26.5, -66.2]),
        ([26.5, -66.2], [26.5, SOUTH]),
    ] {
        let (f, len) = m.wall(a, e);
        b.bar(
            m.brick,
            &f,
            0.0,
            len,
            south - 0.4,
            14.1,
            -0.3,
            0.0,
            skip::CAPS,
        );
        b.bar(
            m.stone,
            &f,
            0.0,
            len,
            south - 0.4,
            south + 0.72,
            0.0,
            0.05,
            0,
        );
        b.bar(m.stone, &f, 0.0, len, 3.5, 3.75, 0.0, 0.05, 0);
        b.bar(m.teal, &f, 0.0, len, 14.1, 14.2, -0.35, 0.06, 0);
    }
    m.level(
        b,
        Skin::from(Surface::ConcreteWall),
        [19.9, -66.1, 26.4, -60.5],
        13.9,
        true,
    );

    let (f, len) = m.wall([EAST_WALL, SOUTH], [EAST_WALL, NORTH_WALL]);
    m.levels(b, &f, [0.0, len], Some(ARCADE));
    b.bar(m.brick, &f, 0.0, len, -0.6, ARCADE, -0.35, 0.0, skip::CAPS);
}

fn lobby(b: &mut Builder, m: &Model, floor: f32) {
    let p = m.palette;
    for w in LOBBY.windows(2) {
        let (f, len) = m.wall(w[0], w[1]);
        // The arcade's ceiling is lower than the corner's.
        let top = if w[1][1] < 3.0 && w[0][1] < 3.0 {
            DECKS[0][0]
        } else {
            CEILING
        };
        m.glazing(b, &f, len, [floor - 0.05, top]);
    }
    let white = p.painted(rgb(0xf1efe8));
    let tile = Skin::new(Surface::Pavers.into(), rgb(0x7d5a4b));
    m.level(b, tile, [23.7, -9.0, 42.0, 8.8], floor + 0.01, true);
    m.level(b, white, [23.7, -9.0, 42.0, 3.0], DECKS[0][0] - 0.05, false);
    // White walls, seen from inside.
    let low = DECKS[0][0];
    for (a, e, v) in [
        ([34.4, 8.8], [34.4, 3.0], [floor, CEILING]),
        ([42.0, -9.0], [23.7, -9.0], [floor, low]),
        ([34.4, 5.5], [42.0, 5.5], [floor, low]),
        ([34.4, 3.0], [23.7, 3.0], [low - 0.05, CEILING]),
    ] {
        let (f, len) = m.wall(a, e);
        b.rect(white, &f, 0.0, len, v[0], v[1], 0.0);
    }
    // The way to the gates: glass over a brick sill.
    let (f, len) = m.wall([42.0, -9.0], [42.0, 5.5]);
    b.bar(m.brick, &f, 0.0, len, -0.4, floor + 0.5, -0.2, 0.0, 0);
    b.bar(
        m.brick,
        &f,
        0.0,
        len,
        floor + 2.6,
        DECKS[0][0],
        -0.2,
        0.0,
        0,
    );
    m.glazing(b, &f.moved(0.0, 0.0, -0.1), len, [floor + 0.5, floor + 2.6]);
    // Name on the glass by the corner.
    let (f, _) = m.wall(LOBBY[0], LOBBY[1]);
    for (k, line) in ["RTD", "1400", "Walnut"].into_iter().enumerate() {
        let t = Text::new(Font::Sans, 0.17, WHITE);
        let at = f.moved(5.6, floor + 3.35 - 0.24 * k as f32, 0.02);
        p.label(b, &at, line, &t);
    }
    if !m.fine {
        return;
    }
    // Ticket windows and seats.
    let (f, _) = m.wall([42.0, -9.0], [23.7, -9.0]);
    for i in 0..3 {
        let u = 5.0 + 3.0 * i as f32;
        b.rect(
            p.painted(rgb(0x2f3b40)),
            &f,
            u,
            u + 1.9,
            floor + 1.1,
            floor + 2.2,
            0.02,
        );
        b.bar(
            m.teal,
            &f,
            u - 0.1,
            u + 2.0,
            floor + 0.95,
            floor + 1.1,
            0.0,
            0.4,
            0,
        );
    }
    let seat = p.painted(rgb(0x2a55b4));
    for [x, y] in [
        [27.2, 5.6],
        [29.8, 5.6],
        [28.4, 1.6],
        [31.6, 2.4],
        [31.0, -3.0],
    ] {
        let c = m.point(x, y, floor);
        b.tube(
            p.painted(rgb(0xb79a72)),
            c,
            c + Vec3::Z * 0.9,
            0.3,
            0.3,
            14,
            true,
        );
        b.lathe(
            seat,
            c + Vec3::Z * 0.42,
            &[(0.3, 0.0), (0.85, 0.0), (0.85, 0.05), (0.3, 0.05)],
            14,
        );
        b.lathe(
            seat,
            c + Vec3::Z * 0.47,
            &[(0.33, 0.0), (0.42, 0.45), (0.38, 0.45)],
            14,
        );
    }
    let lamp = p.lamp(Lamp::Ceiling);
    for i in 0..4 {
        for j in 0..3 {
            let at = m.point(26.8 + 2.2 * i as f32, 7.6 - 2.0 * j as f32, CEILING - 0.02);
            b.rect(lamp, &below(at), -0.09, 0.09, -0.09, 0.09, 0.0);
        }
    }
    for i in 0..5 {
        for j in 0..3 {
            let at = m.point(
                26.0 + 3.4 * i as f32,
                0.8 - 3.4 * j as f32,
                DECKS[0][0] - 0.07,
            );
            b.rect(lamp, &below(at), -0.09, 0.09, -0.09, 0.09, 0.0);
        }
    }
}

fn block(b: &mut Builder, m: &Model) {
    for w in BLOCK.windows(2) {
        let (f, len) = m.wall(w[0], w[1]);
        b.bar(
            m.brick,
            &f,
            0.0,
            len,
            -0.5,
            DECKS[0][0],
            -0.2,
            0.0,
            skip::CAPS,
        );
        b.bar(m.stone, &f, 0.0, len, -0.5, 0.75, 0.0, 0.04, 0);
        b.bar(m.teal, &f, 0.0, len, 1.45, 1.62, 0.0, 0.012, 0);
        // Windows toward the gates.
        if w[1][0] == 34.2 && w[0][0] == 34.2 {
            for i in 0..5 {
                let u = 2.0 + 3.8 * i as f32;
                b.bar(m.teal, &f, u - 0.06, u + 1.86, 1.0, 2.5, 0.0, 0.05, 0);
                b.rect(m.palette.void, &f, u, u + 1.8, 1.06, 2.44, 0.055);
                b.rect(m.palette.clear, &f, u, u + 1.8, 1.06, 2.44, 0.06);
            }
        }
    }
}

/// Columns, beams, and lamps over the bus lane.
fn hall(b: &mut Builder, m: &Model) {
    let p = m.palette;
    let concrete = Skin::new(Surface::ConcreteWall.into(), rgb(0xa9a294));
    let under = DECKS[0][0];
    let mut v = SOUTH + 1.2;
    while v < NORTH_WALL - 0.6 {
        let from = if v > 3.0 { 42.2 } else { 34.4 };
        let from = if v < -30.4 { WEST + 0.4 } else { from };
        let (f, len) = m.wall([from, v], [EAST_WALL - 0.4, v]);
        b.bar(
            concrete.shaded(0.75),
            &f,
            0.0,
            len,
            under - 0.45,
            under,
            -0.1,
            0.1,
            skip::TOP,
        );
        v += 1.2;
    }
    for v in COLUMNS {
        let c = m.point(COLUMN, v, 0.0);
        let r = Vec3::new(0.3, 0.3, 0.0);
        b.cuboid(
            m.brick,
            c - r - Vec3::Z * 0.4,
            c + r + Vec3::Z * (under - 0.45),
        );
        b.cuboid(
            m.stone,
            c - r * 1.15 - Vec3::Z * 0.4,
            c + r * 1.15 + Vec3::Z * 0.7,
        );
    }
    let lamp = p.lamp(Lamp::Ceiling);
    for [u, from] in [[43.6, 9.0], [48.6, 9.0], [53.4, 9.0], [36.4, -32.0]] {
        let mut v = from;
        while v > SOUTH + 1.0 {
            let at = m.point(u, v, under - 0.6);
            b.tube(
                p.painted(rgb(0xd8d5cc)),
                at,
                at + Vec3::Z * 0.35,
                0.14,
                0.14,
                12,
                false,
            );
            b.rect(lamp, &below(at), -0.1, 0.1, -0.1, 0.1, 0.0);
            v -= 4.5;
        }
    }
    for (i, g) in GATES.iter().enumerate() {
        let toward = NORTH.y.atan2(NORTH.x);
        let f = Frame::facing(m.point(g[0], g[1], under - 1.65), toward);
        for (f, back) in [(f, false), (f.flipped(), true)] {
            b.rect(p.painted(rgb(0x17181a)), &f, -0.32, 0.32, 0.0, 0.62, 0.03);
            let t = Text::new(Font::Sans, 0.38, WHITE);
            p.label(b, &f.moved(0.0, 0.12, 0.035), &(i + 1).to_string(), &t);
            if !back {
                for u in [-0.25, 0.25] {
                    b.bar(p.steel, &f, u - 0.01, u + 0.01, 0.62, 1.2, -0.01, 0.01, 0);
                }
            }
        }
    }
}

/// Way up for cars, between the garage and the neighbor.
fn ramp(b: &mut Builder, m: &Model, foot: f32) {
    let concrete = Skin::from(Surface::ConcreteWall);
    let [w, e] = [EAST_WALL, 66.4];
    let slope = [
        [-8.0, foot + 0.02],
        [-38.0, DECKS[0][1]],
        [-47.0, DECKS[0][1]],
    ];
    for s in slope.windows(2) {
        let q = [(w, s[1]), (e, s[1]), (e, s[0]), (w, s[0])];
        b.quad(concrete, q.map(|(u, [v, z])| m.point(u, v, z)));
    }
    let (f, len) = m.wall([e, -47.0], [e, 0.0]);
    b.bar(m.brick, &f, 0.0, 9.0, -0.5, DECKS[0][1] + 1.0, -0.3, 0.0, 0);
    for i in 0..10 {
        let u = 9.0 + 3.0 * i as f32;
        let z = DECKS[0][1] - (DECKS[0][1] - foot) * i as f32 / 10.0;
        b.bar(m.brick, &f, u, u + 3.0, -0.5, z + 1.0, -0.3, 0.0, 0);
    }
    b.bar(m.brick, &f, 39.0, len, -0.5, foot + 1.0, -0.3, 0.0, 0);
    let (f, len) = m.wall([w, -47.0], [e, -47.0]);
    b.bar(m.brick, &f, 0.0, len, -0.5, DECKS[0][1] + 1.0, -0.3, 0.0, 0);
    b.bar(
        m.stone,
        &f,
        0.0,
        len,
        DECKS[0][1] + 1.0,
        DECKS[0][1] + 1.2,
        -0.35,
        0.06,
        0,
    );
}

/// Planters and seat walls at the corner of Canyon Boulevard.
fn plaza(b: &mut Builder, m: &Model, z: f32) {
    let soil = Skin::from(Surface::Dirt);
    let line = [
        [23.6, -70.8],
        [27.2, -70.8],
        [27.2, -73.2],
        [34.4, -73.2],
        [34.4, -70.8],
        [38.0, -70.8],
    ];
    let out = [[23.6, -75.0], [38.0, -75.0]];
    for w in line.windows(2) {
        let (f, len) = m.wall(w[1], w[0]);
        b.bar(m.brick, &f, 0.0, len, z - 0.4, z + 0.5, -0.3, 0.0, 0);
        b.bar(
            m.stone,
            &f,
            -0.03,
            len + 0.03,
            z + 0.5,
            z + 0.58,
            -0.33,
            0.03,
            0,
        );
    }
    for (a, e) in [(out[0], out[1]), (out[1], line[5]), (line[0], out[0])] {
        let (f, len) = m.wall(a, e);
        b.bar(m.brick, &f, 0.0, len, z - 0.4, z + 0.5, -0.3, 0.0, 0);
        b.bar(
            m.stone,
            &f,
            -0.03,
            len + 0.03,
            z + 0.5,
            z + 0.58,
            -0.33,
            0.03,
            0,
        );
    }
    for r in [
        [23.7, -74.9, 27.1, -71.0],
        [27.1, -74.9, 34.5, -73.4],
        [34.5, -74.9, 37.9, -71.0],
    ] {
        m.level(b, soil, r, z + 0.4, true);
    }
}

fn furnish(site: &mut Site) {
    let stand = |site: &Site, p: [f32; 2]| {
        let q = world(p);
        q.extend(site.ground(q, STREET + 0.3))
    };
    for p in GLOBES {
        let at = stand(site, p);
        crate::props::lamp_post(site, Item::Globe, at, 0.0);
    }
    let at = stand(site, [17.3, -25.3]);
    crate::props::lamp_post(
        site,
        Item::Cobra { tall: false },
        at,
        EAST.y.atan2(EAST.x) + PI,
    );
    for (i, p) in TREES.into_iter().enumerate() {
        let at = stand(site, p);
        let mut r = Rng::at(at.x, at.y);
        crate::props::plant(
            site,
            at,
            4.4 + 0.5 * (i % 4) as f32,
            1.0,
            Species::Honeylocust,
            &mut r,
        );
    }
    for (i, p) in BENCHES.into_iter().enumerate() {
        let at = stand(site, p);
        let east = EAST.y.atan2(EAST.x);
        // Seats in the hall face the buses.
        let turn = if i < 7 { PI } else { 0.0 };
        site.add(Item::Bench, at, east + turn);
    }
    for (i, p) in [[25.6, 17.4], [26.3, 17.4]].into_iter().enumerate() {
        let at = stand(site, p);
        site.add(Item::NewsBox(i as u8), at, NORTH.y.atan2(NORTH.x));
    }
    blades(site);
    totem(site);
    corner_signs(site);
    yellow_curbs(site);
}

/// Post beside the newspaper boxes on Walnut Street.
fn corner_signs(site: &mut Site) {
    let p = &site.lib.palette;
    let at = world([24.7, 18.9]);
    let o = site.local(at.extend(site.ground(at, STREET + 0.5)));
    let f = Frame::facing(o, NORTH.y.atan2(NORTH.x));
    let steel = p.steel;
    for b in [&mut site.near, &mut site.far] {
        b.bar(steel, &f, -0.025, 0.025, 0.0, 3.05, -0.025, 0.025, 0);
    }
    let b = &mut site.near;
    let back = f.flipped();
    regulatory::draw(b, p, &f.moved(0.0, 2.85, 0.03), Regulatory::OneWayLeft);
    regulatory::draw(b, p, &back.moved(0.0, 2.85, 0.03), Regulatory::OneWayRight);
    regulatory::draw(b, p, &f.moved(0.0, 2.15, 0.03), Regulatory::NoTurnOnRed);
}

fn yellow_curbs(site: &mut Site) {
    const TOP: f32 = 0.15;
    let paint = site.lib.palette.painted(rgb(0xc9a92c));
    for line in YELLOW_CURBS {
        let edges: Vec<[Vec3; 3]> = line
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let along = Vec2::from(line[(i + 1).min(line.len() - 1)])
                    - Vec2::from(line[i.saturating_sub(1)]);
                let left = along.normalize_or_zero().perp();
                let at = |d: f32| world((Vec2::from(p) + left * d).to_array());
                let road = site.ground(at(0.25), STREET);
                let walk = site.ground(at(-TOP), STREET) + 0.008;
                [(0.012, road), (0.012, walk), (-TOP, walk)]
                    .map(|(d, z)| site.local(at(d).extend(z)))
            })
            .collect();
        for w in edges.windows(2) {
            let (a, b) = (w[0], w[1]);
            site.near.quad(paint, [b[0], a[0], a[1], b[1]]);
            site.near.quad(paint, [b[1], a[1], a[2], b[2]]);
        }
    }
}

/// Letters of the gates on 14th and Walnut Streets, on the lamps' posts.
fn blades(site: &mut Site) {
    let service = site.service;
    for (k, id) in ["33236", "10097", "34280", "34282", "19825"]
        .into_iter()
        .enumerate()
    {
        let at = world(GLOBES[k]);
        let o = site.local(at.extend(site.ground(at, STREET + 0.3)));
        let letter = ["A", "B", "C", "D", "J"][k];
        // Seen from along the street.
        let way = if k == 4 { EAST } else { NORTH };
        let stop = service.stop(id);
        super::stops::blade(
            &mut site.near,
            &mut site.far,
            &site.lib.palette,
            o + Vec3::Z * 2.1,
            way.y.atan2(way.x),
            letter,
            stop,
        );
    }
}

/// Blue map of downtown.
fn totem(site: &mut Site) {
    let p = &site.lib.palette;
    let at = world([22.6, 16.4]);
    let o = site.local(at.extend(site.ground(at, STREET + 1.0)));
    let f = Frame::facing(o, NORTH.y.atan2(NORTH.x));
    let blue = p.painted(rgb(0x2b4a96));
    site.far
        .bar(blue, &f, -0.36, 0.36, 0.0, 2.6, -0.06, 0.06, 0);
    let b = &mut site.near;
    for u in [-0.34, 0.3] {
        b.bar(p.steel, &f, u, u + 0.04, 0.0, 2.6, -0.03, 0.03, 0);
    }
    b.bar(blue, &f, -0.3, 0.3, 0.7, 2.55, -0.04, 0.04, 0);
    for f in [f, f.flipped()] {
        let t = Text::new(Font::Sans, 0.075, WHITE).ink(Ink::Paint);
        p.label_within(b, &f.moved(0.0, 2.38, 0.045), "DOWNTOWN", &t, 0.54);
        p.label_within(b, &f.moved(0.0, 2.26, 0.045), "BOULDER", &t, 0.54);
        let map = f.at(0.0, 1.55, 0.042);
        b.tube(
            p.painted(rgb(0xe6dfc8)),
            map,
            map + f.n * 0.004,
            0.24,
            0.24,
            24,
            true,
        );
    }
}

fn lights(site: &mut Site) {
    let mut lamp = |p: [f32; 2], z: f32, warm: f32, candela: f32, reach: f32| {
        let at = world(p).extend(STREET + z).as_dvec3();
        site.out
            .always
            .push(Light::point(at, kelvin(warm), candela, reach));
    };
    for v in [6.0, -8.0, -22.0, -36.0, -50.0, -60.0] {
        lamp([48.5, v], 4.0, 3900.0, 520.0, 17.0);
    }
    for v in [-38.0, -54.0] {
        lamp([31.0, v], 4.0, 3900.0, 300.0, 15.0);
    }
    lamp([29.0, 5.6], 5.9, 3900.0, 700.0, 14.0);
    lamp([37.0, -1.0], 4.1, 3900.0, 420.0, 13.0);
    lamp([27.0, -5.0], 4.1, 3900.0, 380.0, 10.0);
    // Lamps on the piers.
    for v in [2.4, -16.6, -28.6, -44.6, -59.0] {
        lamp([18.9, v], 3.2, 3000.0, 90.0, 9.0);
    }
    lamp([20.0, 14.4], 3.9, 3000.0, 110.0, 9.0);
}

/// What hangs on a signal's arm, in meters from the pole.
pub(crate) struct Arm {
    /// Empty where the heads follow the lanes.
    pub heads: &'static [f32],
    pub signs: &'static [(f32, Regulatory)],
    /// Low on the pole, toward the street which crosses from the left.
    pub low: Option<Regulatory>,
}

/// Southbound at Walnut Street.
const FROM_NORTH: Arm = Arm {
    heads: &[4.6, 11.0],
    signs: &[
        (5.7, Regulatory::NoRight),
        (6.8, Regulatory::DoNotEnter),
        (6.8, Regulatory::BikeAndBusExcepted),
        (7.9, Regulatory::OneWayLeft),
        (9.4, Regulatory::LeftOnly),
    ],
    low: None,
};

/// Eastbound at Walnut Street.
const ON_WALNUT: Arm = Arm {
    heads: &[],
    signs: &[],
    low: Some(Regulatory::OneWayLeft),
};

/// Northbound at Canyon Boulevard.
const FROM_SOUTH: Arm = Arm {
    heads: &[5.4],
    signs: &[
        (4.3, Regulatory::DoNotEnter),
        (4.3, Regulatory::BikeAndBusExcepted),
    ],
    low: None,
};

/// Eastbound at 14th Street.
const FROM_WEST: Arm = Arm {
    heads: &[],
    signs: &[
        (3.1, Regulatory::NoLeft),
        (3.1, Regulatory::BikeAndBusExcepted),
    ],
    low: None,
};

/// The arm over traffic toward the block which only buses and bikes may enter.
pub(crate) fn arm(pole: Vec2, travel: Vec2) -> Option<&'static Arm> {
    let p = plan(pole);
    if !(-20.0..35.0).contains(&p.x) {
        return None;
    }
    let north = travel.dot(NORTH);
    let east = travel.dot(EAST) > 0.9;
    if north < -0.9 && (8.0..40.0).contains(&p.y) {
        Some(&FROM_NORTH)
    } else if north > 0.9 && (-105.0..-60.0).contains(&p.y) {
        Some(&FROM_SOUTH)
    } else if east && (-110.0..-70.0).contains(&p.y) {
        Some(&FROM_WEST)
    } else if east && (8.0..40.0).contains(&p.y) {
        Some(&ON_WALNUT)
    } else {
        None
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Paint {
    Brick,
    Yellow,
    White,
}

/// Crosswalks and lines which the map's lanes do not give, by their corners.
pub(crate) fn paint() -> Vec<(Paint, [DVec2; 4])> {
    let at = |[u, v]: [f64; 2]| ORIGIN.as_dvec2() + EAST.as_dvec2() * u + NORTH.as_dvec2() * v;
    let line = |a: [f64; 2], b: [f64; 2], width: f64| {
        let (a, b) = (at(a), at(b));
        let side = (b - a).normalize().perp() * width / 2.0;
        [a - side, b - side, b + side, a + side]
    };
    let mut out: Vec<_> = PAVERS
        .iter()
        .map(|&[w, e, s, n]| (Paint::Brick, [[w, s], [e, s], [e, n], [w, n]].map(at)))
        .collect();

    // The way out of the hall.
    let [w, e, s, n] = HATCHED;
    let mut yellow = |a, b| out.push((Paint::Yellow, line(a, b, 0.12)));
    yellow([w - 0.6, s], [e, s]);
    yellow([w, n], [e, n]);
    for i in 0..=((e - w - 1.6) / 1.35) as usize {
        let u = w + 1.35 * i as f64;
        yellow([u, s], [u + 1.6, n]);
    }

    for u in [7.75, 7.97] {
        yellow([u, -67.0], [u, -58.3]);
    }
    let [w, e, s, n] = WAY_IN_WALK;
    yellow([w, s], [e, s]);
    yellow([w, n], [e, n]);
    for i in 0..=((e - w) / 0.72) as usize {
        let u = w + 0.72 * i as f64;
        yellow([u, s], [u, n]);
    }
    let mut white = |a, b, width| out.push((Paint::White, line(a, b, width)));
    white([1.3, -67.6], [8.0, -67.6], 0.6);
    white([6.9, 13.65], [13.5, 13.65], 0.6);
    let diamond = [[5.75, -58.3], [6.2, -61.6], [5.75, -64.9], [5.3, -61.6]];
    for i in 0..4 {
        white(diamond[i], diamond[(i + 1) % 4], 0.2);
    }
    // The way of a left turn onto Walnut Street.
    let turn = [
        [8.6, 37.5],
        [8.6, 36.0],
        [9.2, 33.8],
        [10.5, 31.8],
        [12.5, 30.2],
        [14.5, 29.2],
        [17.0, 28.4],
    ];
    for w in turn.windows(2) {
        white(w[0], w[1], 0.15);
    }
    // Room on Canyon Boulevard for buses which leave the hall.
    white([35.2, -79.0], [53.0, -78.9], 0.25);
    white([35.3, -82.8], [53.6, -82.6], 0.25);
    white([35.4, -80.7], [35.4, -81.6], 0.35);
    white([53.5, -80.5], [53.5, -81.4], 0.35);
    white([23.0, -84.8], [39.6, -84.7], 0.2);
    white([24.7, -81.2], [27.8, -81.2], 0.12);
    out
}

/// Words and arrows on Canyon Boulevard: shapes, place, and way of travel.
pub(crate) fn stamps() -> Vec<(Vec<Vec<Vec2>>, DVec2, DVec2)> {
    let east = EAST.as_dvec2();
    let at = |u: f64, v: f64| ORIGIN.as_dvec2() + east * u + NORTH.as_dvec2() * v;
    let word = glyphs::word;
    let left = || glyphs::arrow(TURN_LEFT);
    vec![
        (left(), at(-29.6, -88.2), east),
        (word("BUS", 1.7, 2.5), at(-23.7, -88.1), east),
        (word("ONLY", 2.0, 2.5), at(-18.8, -88.1), east),
        (word("DO", 1.1, 2.5), at(51.9, -80.95), -east),
        (word("NOT", 1.5, 2.5), at(45.8, -81.0), -east),
        (word("BLOCK", 2.2, 2.5), at(39.7, -81.0), -east),
        (left(), at(35.9, -86.3), -east),
    ]
}

/// Whether [`stamps`] stand in for the lanes' usual words and arrows.
pub(crate) fn stamped(p: DVec2) -> bool {
    let d = p - ORIGIN.as_dvec2();
    let (u, v) = (d.dot(EAST.as_dvec2()), d.dot(NORTH.as_dvec2()));
    let west = (-50.0..0.0).contains(&u) && (-99.0..-86.0).contains(&v);
    let east = (18.0..60.0).contains(&u) && (-89.0..-77.0).contains(&v);
    west || east
}

/// Whether [`paint`] stands in for the usual lane lines: Canyon Boulevard
/// toward 14th Street.
pub(crate) fn lined(p: DVec2) -> bool {
    let d = p - ORIGIN.as_dvec2();
    let (u, v) = (d.dot(EAST.as_dvec2()), d.dot(NORTH.as_dvec2()));
    (18.0..54.0).contains(&u) && (-87.0..-77.5).contains(&v)
}

/// Whether [`joints`] stand in for the usual ones.
pub(crate) fn jointed(p: DVec2) -> bool {
    let d = p - ORIGIN.as_dvec2();
    let [w, e, s, n] = SLAB;
    (w..e).contains(&d.dot(EAST.as_dvec2())) && (s..n).contains(&d.dot(NORTH.as_dvec2()))
}

/// Joints in the concrete of 14th Street, by their ends.
pub(crate) fn joints() -> Vec<[DVec2; 2]> {
    let at = |u: f64, v: f64| ORIGIN.as_dvec2() + EAST.as_dvec2() * u + NORTH.as_dvec2() * v;
    let [w, e, s, _] = SLAB;
    let mut out = Vec::new();
    let mut v = SLAB_NORTH;
    while v > s {
        let next = (v - SLAB_LENGTH).max(s);
        out.push([at(w, v), at(e, v)]);
        out.extend(LANES.map(|u| [at(u, v), at(u, next)]));
        v = next;
    }
    out
}

/// Whether a crosswalk is a plain strip of red pavement, as on University
/// Avenue at Broadway.
pub(crate) fn red_crosswalk(p: DVec2) -> bool {
    const PLACES: [[f64; 2]; 2] = [[40.010499, -105.277068], [40.010505, -105.276739]];
    PLACES
        .iter()
        .any(|&[lat, lon]| project(lat, lon).distance(p) < 7.0)
}

/// Whether a crosswalk differs from the usual white bars.
pub(crate) fn special_crosswalk(p: DVec2) -> bool {
    let d = p - ORIGIN.as_dvec2();
    let (u, v) = (d.dot(EAST.as_dvec2()), d.dot(NORTH.as_dvec2()));
    PAVERS
        .iter()
        .chain([&HATCHED, &WAY_IN_WALK])
        .any(|[w, e, s, n]| (*w..*e).contains(&u) && (s - 3.0..n + 3.0).contains(&v))
}
