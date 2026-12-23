//! Union Station's bus concourse, its pavilions, and the train hall's roof.
//! Distances run along 17th Street (`s`, toward the river) and along the
//! tracks (`n`, northeast).

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rtd_core::world::Building;
use rtd_render::{Light, Surface, kelvin};

use super::stops;
use crate::kit::{Builder, Color, Frame, Skin, WHITE, bounding_box, rgb, ring, skip};
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use crate::props::{Item, Site};

const RIVER: Vec2 = Vec2::new(-0.70509, 0.70911);
const NORTHEAST: Vec2 = Vec2::new(0.70911, 0.70509);

const FLOOR: f32 = 1575.3;
/// Inner faces of the walls between the hall and the bus lanes.
const WALLS: [f32; 2] = [17.6, 40.4];
const ENDS: [f32; 2] = [90.0, 350.0];
/// Edges of the bus lanes.
const CURBS: [f32; 2] = [13.8, 44.2];
/// Underside of the soffit over the doors, and of the ceiling.
const SOFFIT: f32 = 3.3;
const CEILING: f32 = 4.7;

/// Gates and how far along the hall their doors stand.
const WEST: [(u8, f32); 11] = [
    (1, 98.5),
    (2, 119.0),
    (3, 140.0),
    (4, 169.5),
    (5, 191.0),
    (6, 218.0),
    (7, 241.0),
    (8, 262.0),
    (9, 289.0),
    (10, 317.0),
    (11, 340.0),
];
const EAST: [(u8, f32); 11] = [
    (22, 99.0),
    (21, 121.0),
    (20, 144.0),
    (19, 167.0),
    (18, 187.0),
    (17, 219.0),
    (16, 241.0),
    (15, 265.0),
    (14, 289.0),
    (13, 321.0),
    (12, 342.0),
];

/// Middle and half size of the train hall's roof.
const ROOF: (Vec2, Vec2) = (Vec2::new(118.5, 26.5), Vec2::new(31.5, 83.5));
const TRACK_LEVEL: f32 = 1582.2;

/// Tracks that end in the hall.
const ENDINGS: [(u8, f32, f32); 6] = [
    (1, 95.2, -35.0),
    (2, 100.4, -35.0),
    (4, 114.4, -46.0),
    (5, 121.0, -46.0),
    (7, 135.4, -35.0),
    (8, 141.1, 53.0),
];

const GRAY: Color = rgb(0xaeb2b3);
const ALUMINUM: Color = rgb(0xb9bdbe);
const BLACK: Color = rgb(0x17181a);
const FABRIC: Color = rgb(0xf4f2ea);
const STEEL: Color = rgb(0xe9ebe9);

fn along(p: Vec2) -> Vec2 {
    Vec2::new(p.dot(RIVER), p.dot(NORTHEAST))
}

/// In the bus concourse, or the bus lanes on either side.
pub(super) fn inside(p: Vec2) -> bool {
    let q = along(p);
    (ENDS[0] - 8.0..ENDS[1] + 8.0).contains(&q.x) && (10.0..48.0).contains(&q.y)
}

/// Whether the hall opens onto the bus lane there, so that no tunnel wall
/// belongs between them.
pub(super) fn opens(p: Vec2) -> bool {
    let q = along(p);
    (ENDS[0]..ENDS[1]).contains(&q.x) && (CURBS[0] - 1.0..CURBS[1] + 1.0).contains(&q.y)
}

/// Whether models here take the place of a building.
pub(super) fn replaces(b: &Building) -> bool {
    let (c, _, _) = bounding_box(&ring(&b.footprint.outer));
    let q = along(c);
    let roof = (q - ROOF.0).abs().cmplt(ROOF.1 + Vec2::splat(4.0)).all();
    let vents = (150.0..330.0).contains(&q.x) && (24.0..40.0).contains(&q.y);
    let (hall, small) = (b.name.as_deref(), b.height < 24.0 && b.name.is_none());
    matches!(hall, Some("Union Station Pavilion" | "Chestnut Pavilion")) || small && (roof || vents)
}

pub(super) fn build(site: &mut Site) {
    let middle = RIVER * 220.0 + NORTHEAST * 29.0;
    if rtd_core::geo::TileId::containing(middle.as_dvec2()) != site.input.tile.id {
        return;
    }
    hall(site);
    pavilions(site);
    vents(site);
    roof(site);
    endings(site);
}

struct Plan {
    shift: Vec2,
    z: f32,
}

impl Plan {
    fn new(s: &Site, z: f32) -> Self {
        Self {
            shift: s.origin.truncate().as_vec2(),
            z: z - s.origin.z as f32,
        }
    }

    fn at(&self, s: f32, n: f32, up: f32) -> Vec3 {
        (RIVER * s + NORTHEAST * n - self.shift).extend(self.z + up)
    }

    /// Wall along the hall, seen from the northeast or the southwest.  `u`
    /// runs toward the river when `northeast`, and the other way if not.
    fn wall(&self, s: f32, n: f32, northeast: bool) -> Frame {
        let k = if northeast { 1.0 } else { -1.0 };
        Frame {
            o: self.at(s, n, 0.0),
            r: (RIVER * k).extend(0.0),
            up: Vec3::Z,
            n: (NORTHEAST * k).extend(0.0),
        }
    }

    fn sheet(&self, b: &mut Builder, k: Skin, s: [f32; 2], n: [f32; 2], up: f32, faces_up: bool) {
        let q = [
            self.at(s[0], n[0], up),
            self.at(s[0], n[1], up),
            self.at(s[1], n[1], up),
            self.at(s[1], n[0], up),
        ];
        b.quad(
            k,
            if faces_up {
                q
            } else {
                [q[1], q[0], q[3], q[2]]
            },
        );
    }
}

fn hall(site: &mut Site) {
    let plan = Plan::new(site, FLOOR);
    let lib = site.lib;
    let p = &lib.palette;
    let service = site.service;
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        let sky = std::mem::replace(&mut b.sky, 30);
        let pale = Skin::new(p.matte, rgb(0xd9d4c8));
        let dark = Skin::new(p.matte, rgb(0x54585c));
        plan.sheet(b, pale, ENDS, WALLS, 0.0, true);
        let steps = ((ENDS[1] - ENDS[0]) / if fine { 1.3 } else { 6.5 }) as i32;
        for (k, sign) in [(0, 1.0f32), (1, -1.0)] {
            let edge = |i: i32| {
                let s = ENDS[0] + (ENDS[1] - ENDS[0]) * i as f32 / steps as f32;
                (s, 4.4 + 1.3 * (s * 0.21 + k as f32).sin())
            };
            for i in 0..steps {
                let ((s0, w0), (s1, w1)) = (edge(i), edge(i + 1));
                let n = WALLS[k];
                let q = [
                    plan.at(s0, n, 0.006),
                    plan.at(s0, n + w0 * sign, 0.006),
                    plan.at(s1, n + w1 * sign, 0.006),
                    plan.at(s1, n, 0.006),
                ];
                b.quad(
                    dark,
                    if sign > 0.0 {
                        q
                    } else {
                        [q[1], q[0], q[3], q[2]]
                    },
                );
            }
            // Sidewalk where riders board, with a yellow edge.
            let (wall, curb) = (WALLS[k], CURBS[k]);
            let concrete = Skin::from(Surface::Sidewalk).shaded(0.8);
            let span = |a: f32, z: f32| [a.min(z), a.max(z)];
            plan.sheet(b, concrete, ENDS, span(curb, wall), 0.0, true);
            let paint = p.painted(rgb(0xe2b22c));
            plan.sheet(b, paint, ENDS, span(curb, curb + 0.16 * sign), 0.004, true);
            let face = plan.wall(if k == 0 { ENDS[1] } else { ENDS[0] }, curb, k == 1);
            b.rect(paint, &face, 0.0, ENDS[1] - ENDS[0], -0.4, 0.0, 0.0);
            let over = Skin::from(Surface::ConcreteWall).shaded(0.75);
            plan.sheet(b, over, ENDS, span(curb, wall), 5.0, false);
            // Soffit over the doors, and yellow glass tile above.
            let inner = WALLS[k] + 2.3 * sign;
            let white = p.painted(rgb(0xe9e8e2));
            plan.sheet(b, white, ENDS, span(WALLS[k], inner), SOFFIT, false);
            let f = plan.wall(if k == 0 { ENDS[0] } else { ENDS[1] }, inner, k == 0);
            tiles(b, p, &f, ENDS[1] - ENDS[0], fine);
        }
        ceiling(b, p, &plan, fine);
        for (gates, k) in [(WEST, 0), (EAST, 1)] {
            wall(b, p, &plan, &gates, k, fine);
        }
        ends(b, p, &plan);
        b.sky = sky;
    }
    // Screens show what leaves from each gate.
    let near = &mut site.near;
    for (gates, k) in [(WEST, 0usize), (EAST, 1)] {
        for (g, s) in gates {
            let f = plan.wall(s, WALLS[k], k == 0);
            let name = format!("B{g}");
            let stop = service.gate(&name);
            screen(near, p, &f.moved(-2.75, 2.15, 0.27), &name, stop);
            gate_disk(near, p, &f.moved(1.9, 2.72, 0.7).turned(PI / 2.0), &name);
        }
    }
    let kinds = [
        ("Gates B1 - B5", "Wynkoop St"),
        ("Gates B6 - B11", "Chestnut Pl"),
    ];
    for (i, s) in [128.0, 180.0, 230.0, 280.0, 330.0].into_iter().enumerate() {
        let f = Frame {
            o: plan.at(s, 29.0, 3.3),
            r: (-NORTHEAST).extend(0.0),
            up: Vec3::Z,
            n: (-RIVER).extend(0.0),
        };
        overhead(
            near,
            p,
            &f,
            &[kinds[1].0, "Gates B12 - B17", "Light Rail"],
            kinds[1].1,
        );
        let lines = [kinds[0].0, "Gates B18 - B22", "Commuter Rail"];
        overhead(near, p, &f.flipped(), &lines, kinds[0].1);
        // Black seats, back to back.
        for k in [-9.0f32, 9.0] {
            for n in [24.0f32, 34.0] {
                let q = RIVER * (s + k + i as f32) + NORTHEAST * n;
                let turn = NORTHEAST.y.atan2(NORTHEAST.x);
                for (d, h) in [(0.32, turn), (-0.32, turn + PI)] {
                    let q = q + NORTHEAST * d;
                    let world = q.extend(FLOOR + 0.006);
                    seat(&mut site.out, lib, Item::Bench, world, h);
                }
            }
        }
    }
    let mut s = ENDS[0] + 8.0;
    while s < ENDS[1] {
        for (n, z, power) in [(29.0, 4.4, 900.0), (15.6, 4.6, 260.0), (42.4, 4.6, 260.0)] {
            let at = (RIVER * s + NORTHEAST * n).extend(FLOOR + z);
            site.out.always.push(Light::point(
                at.as_dvec3(),
                kelvin(if n == 29.0 { 4000.0 } else { 3600.0 }),
                power,
                18.0,
            ));
        }
        s += 13.0;
    }
}

fn seat(
    out: &mut crate::props::Furniture,
    lib: &crate::props::Library,
    item: Item,
    at: Vec3,
    heading: f32,
) {
    out.instances.push(rtd_render::Instance::new(
        lib.mesh(item),
        rtd_render::Transform::heading(at.as_dvec3(), heading),
    ));
}

/// Band of glass tile in uneven yellows.
fn tiles(b: &mut Builder, p: &Palette, f: &Frame, len: f32, fine: bool) {
    let (lo, hi) = (SOFFIT, CEILING);
    b.rect(p.painted(rgb(0xd9cf3a)), f, 0.0, len, lo, hi, 0.0);
    b.bar(
        p.painted(rgb(0x8e9294)),
        f,
        0.0,
        len,
        lo - 0.06,
        lo,
        -0.02,
        0.03,
        0,
    );
    if !fine {
        return;
    }
    let mut r = crate::kit::Rng::new(17);
    let shades = [0xe6dc52, 0xcfc02a, 0xefe98c, 0xc4b41f];
    let mut u = 0.0;
    while u < len - 0.6 {
        for row in 0..6 {
            if r.chance(0.55) {
                let v = lo + 0.02 + row as f32 * 0.23;
                let w = r.range(0.15, 0.6);
                b.rect(
                    p.painted(rgb(r.pick(&shades))),
                    f,
                    u,
                    u + w,
                    v,
                    v + 0.22,
                    0.003,
                );
            }
        }
        u += 0.6;
    }
}

fn ceiling(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let white = p.painted(rgb(0xeeede8));
    let (n0, n1) = (WALLS[0] + 2.3, WALLS[1] - 2.3);
    // A shallow curve across the hall.
    let bays = if fine { 10 } else { 4 };
    let at = |i: usize| {
        let t = i as f32 / bays as f32;
        (n0 + (n1 - n0) * t, CEILING + 0.55 * (t * PI).sin())
    };
    for i in 0..bays {
        let ((a, za), (z, zz)) = (at(i), at(i + 1));
        b.quad(
            white,
            [
                plan.at(ENDS[1], a, za),
                plan.at(ENDS[1], z, zz),
                plan.at(ENDS[0], z, zz),
                plan.at(ENDS[0], a, za),
            ],
        );
    }
    let mut s = ENDS[0] + 2.0;
    while s < ENDS[1] - 3.0 {
        for i in [2usize, 5, 8] {
            let t = i as f32 / 10.0;
            let n = n0 + (n1 - n0) * t;
            let z = CEILING + 0.55 * (t * PI).sin() - 0.03;
            plan.sheet(
                b,
                p.lamp(Lamp::Ceiling).into(),
                [s, s + 2.6],
                [n - 0.09, n + 0.09],
                z,
                false,
            );
        }
        if fine {
            for n in [15.6, 42.4] {
                let k = p.lamp(Lamp::Ceiling).into();
                plan.sheet(b, k, [s, s + 1.2], [n - 0.08, n + 0.08], 4.95, false);
            }
        }
        s += 4.3;
    }
}

/// Glass between gray columns, with a pair of doors at each gate.
fn wall(b: &mut Builder, p: &Palette, plan: &Plan, gates: &[(u8, f32)], k: usize, fine: bool) {
    let frame = p.painted(ALUMINUM);
    let gray = p.painted(GRAY);
    let northeast = k == 0;
    let f = plan.wall(0.0, WALLS[k], northeast);
    let turn = |s: f32| if northeast { s } else { -s };
    let depth = 0.2;
    let column = |b: &mut Builder, c: f32, w: f32| {
        let c = turn(c);
        b.bar(
            gray,
            &f,
            c - w / 2.0,
            c + w / 2.0,
            0.0,
            5.0,
            -depth - 0.1,
            0.22,
            skip::CAPS,
        );
        if fine {
            for v in [0.25, 1.35, 2.45] {
                b.rect(
                    p.painted(rgb(0x6f7476)),
                    &f,
                    c - w / 2.0,
                    c + w / 2.0,
                    v,
                    v + 0.012,
                    0.222,
                );
            }
            let base = p.painted(rgb(0x84898b));
            b.rect(base, &f, c - w / 2.0, c + w / 2.0, 0.0, 0.2, 0.223);
        }
    };
    // Columns stand upstream of the doors and midway between gates.
    let mut posts = vec![ENDS[0], ENDS[1]];
    for (i, g) in gates.iter().enumerate() {
        let left = if northeast { -2.75 } else { 2.75 };
        posts.push(g.1 + left);
        if let Some(n) = gates.get(i + 1) {
            let mid = (g.1 + n.1) / 2.0;
            if n.1 - g.1 > 16.0 {
                posts.push(mid + if northeast { 1.0 } else { -1.0 });
            }
        }
    }
    posts.sort_by(f32::total_cmp);
    posts.dedup_by(|a, z| (*a - *z).abs() < 2.0);
    for &c in &posts {
        column(b, c, 1.9);
    }
    for w in posts.windows(2) {
        let (a, z) = (w[0] + 0.95, w[1] - 0.95);
        if z - a < 0.4 {
            continue;
        }
        let door = gates.iter().map(|g| g.1).find(|g| (a..z).contains(g));
        let mut runs = Vec::new();
        match door {
            Some(g) => runs.extend([(a, g - 1.0), (g + 1.0, z)]),
            None => runs.push((a, z)),
        }
        let edge = |b: &mut Builder, s: f32, top: f32| {
            let c = turn(s);
            b.bar(
                frame,
                &f,
                c - 0.035,
                c + 0.035,
                0.0,
                top,
                -0.07,
                0.07,
                skip::CAPS,
            );
        };
        for (a, z) in runs {
            if z - a < 0.3 {
                continue;
            }
            let (u0, u1) = (turn(a).min(turn(z)), turn(a).max(turn(z)));
            b.rect(p.clear, &f, u0, u1, 0.12, SOFFIT, 0.0);
            b.bar(frame, &f, u0, u1, 0.0, 0.14, -0.07, 0.07, 0);
            let n = ((z - a) / 1.5).ceil() as usize;
            for i in 0..=n {
                edge(b, a + (z - a) * i as f32 / n as f32, SOFFIT);
            }
        }
        let (u0, u1) = (turn(a).min(turn(z)), turn(a).max(turn(z)));
        b.bar(frame, &f, u0, u1, 2.36, 2.44, -0.07, 0.07, 0);
        b.bar(gray, &f, u0, u1, SOFFIT, 5.0, -depth, 0.05, 0);
        let Some(g) = door else { continue };
        let c = turn(g);
        b.rect(p.clear, &f, c - 1.0, c + 1.0, 2.44, SOFFIT, 0.0);
        for (d0, d1) in [(c - 0.97, c - 0.01), (c + 0.01, c + 0.97)] {
            b.rect(p.clear, &f, d0 + 0.12, d1 - 0.12, 0.3, 2.2, 0.0);
            for (x0, x1, y0, y1) in [
                (d0, d0 + 0.12, 0.0, 2.36),
                (d1 - 0.12, d1, 0.0, 2.36),
                (d0 + 0.12, d1 - 0.12, 0.0, 0.3),
                (d0 + 0.12, d1 - 0.12, 2.2, 2.36),
            ] {
                b.bar(frame, &f, x0, x1, y0, y1, -0.025, 0.025, 0);
            }
            if fine {
                b.rect(
                    p.sheeted(rgb(0xd98a2b)),
                    &f,
                    d0 + 0.25,
                    d1 - 0.25,
                    1.32,
                    1.46,
                    0.006,
                );
                let u = if d0 < c - 0.5 { d1 - 0.06 } else { d0 + 0.06 };
                for d in [0.09f32, -0.09] {
                    b.tube(
                        p.steel,
                        f.at(u, 0.85, d),
                        f.at(u, 1.25, d),
                        0.013,
                        0.013,
                        6,
                        true,
                    );
                }
            }
        }
        if fine {
            // Exit sign over the doors.
            b.rect(
                p.lamp(Lamp::PanelGreen),
                &f,
                c - 0.18,
                c + 0.18,
                2.52,
                2.7,
                0.08,
            );
            let t = Text::new(Font::Sans, 0.11, WHITE)
                .align(Align::Center)
                .ink(Ink::Lit);
            p.label(b, &f.moved(c, 2.56, 0.083), "EXIT", &t);
        }
    }
}

fn ends(b: &mut Builder, p: &Palette, plan: &Plan) {
    for (s, k) in [(ENDS[0], 1.0f32), (ENDS[1], -1.0)] {
        let f = Frame {
            o: plan.at(s, 29.0, 0.0),
            r: (-NORTHEAST * k).extend(0.0),
            up: Vec3::Z,
            n: (RIVER * k).extend(0.0),
        };
        let half = (WALLS[1] - WALLS[0]) / 2.0;
        b.rect(p.painted(GRAY), &f, -half, half, 0.0, 5.4, 0.0);
        b.rect(p.painted(rgb(0xc9cccb)), &f, -4.0, 4.0, 0.0, 4.2, 0.01);
        // Departures wall.
        for i in 0..8 {
            let u = -3.3 + i as f32 * 0.94;
            b.bar(
                p.painted(BLACK),
                &f,
                u - 0.44,
                u + 0.44,
                2.35,
                3.95,
                0.02,
                0.1,
                0,
            );
            b.rect(
                p.lamp(Lamp::PanelWhite),
                &f,
                u - 0.41,
                u + 0.41,
                2.38,
                3.92,
                0.102,
            );
            b.rect(
                p.sheeted(rgb(0x4a4f55)),
                &f,
                u - 0.41,
                u + 0.41,
                3.62,
                3.68,
                0.104,
            );
            for r in 0..9 {
                let v = 3.5 - r as f32 * 0.12;
                let ink = p.sheeted(rgb(0x40454b));
                b.rect(ink, &f, u - 0.37, u - 0.27, v, v + 0.035, 0.104);
                b.rect(ink, &f, u - 0.2, u + 0.1, v, v + 0.03, 0.104);
                b.rect(ink, &f, u + 0.24, u + 0.37, v, v + 0.035, 0.104);
            }
        }
    }
}

/// White table of departures.
fn screen(b: &mut Builder, p: &Palette, f: &Frame, gate: &str, stop: Option<&super::Stop>) {
    let (w, h) = (1.1, 0.64);
    let u = w / 2.0;
    b.bar(p.painted(BLACK), f, -u, u, 0.0, h, 0.0, 0.07, 0);
    let f = f.moved(0.0, 0.0, 0.072);
    b.rect(
        p.lamp(Lamp::PanelWhite),
        &f,
        -u + 0.03,
        u - 0.03,
        0.03,
        h - 0.03,
        0.0,
    );
    let t = Text::new(Font::Sans, 0.055, rgb(0x33383d));
    p.label(
        b,
        &f.moved(-u + 0.07, h - 0.12, 0.002),
        &format!("Gate {gate}"),
        &t,
    );
    p.logo(b, &f.moved(u - 0.11, h - 0.095, 0.002), Logo::Square, 0.1);
    b.rect(
        p.sheeted(rgb(0x4a4f55)),
        &f,
        -u + 0.03,
        u - 0.03,
        h - 0.19,
        h - 0.155,
        0.001,
    );
    let Some(stop) = stop else { return };
    let t = Text::new(Font::Sans, 0.045, rgb(0x23272b));
    for (i, c) in stop.routes.iter().take(5).enumerate() {
        let v = h - 0.265 - i as f32 * 0.07;
        p.label_within(b, &f.moved(-u + 0.07, v, 0.002), &c.route, &t, 0.16);
        let place = stops::title(&c.headsign);
        p.label_within(b, &f.moved(-u + 0.26, v, 0.002), &place, &t, 0.72);
    }
}

fn gate_disk(b: &mut Builder, p: &Palette, f: &Frame, gate: &str) {
    for f in [*f, f.flipped()] {
        b.disc(
            p.painted(rgb(0xd4d7d8)),
            f.at(0.0, 0.0, 0.015),
            f.n,
            0.31,
            32,
        );
        b.disc(p.painted(BLACK), f.at(0.0, 0.0, 0.018), f.n, 0.29, 32);
        let t = Text::new(Font::Sans, 0.09, WHITE).align(Align::Center);
        p.label(b, &f.moved(0.0, 0.09, 0.02), "GATE", &t);
        let t = Text::new(Font::Sans, 0.22, WHITE).align(Align::Center);
        p.label_within(b, &f.moved(0.0, -0.16, 0.02), gate, &t, 0.46);
    }
    b.tube(
        p.steel,
        f.at(0.0, 0.3, 0.0),
        f.at(0.0, 0.58, 0.0),
        0.015,
        0.015,
        6,
        false,
    );
}

fn overhead(b: &mut Builder, p: &Palette, f: &Frame, lines: &[&str], exit: &str) {
    let u = 1.9;
    b.bar(
        p.painted(rgb(0xb9bdbe)),
        f,
        -u,
        u,
        0.0,
        0.8,
        0.0,
        0.05,
        skip::BACK,
    );
    b.rect(p.painted(BLACK), f, -u + 0.03, u - 0.03, 0.03, 0.77, 0.052);
    let t = Text::new(Font::Sans, 0.13, WHITE);
    for (i, l) in lines.iter().enumerate() {
        p.label(b, &f.moved(-u + 0.36, 0.58 - i as f32 * 0.21, 0.054), l, &t);
    }
    let t = t.align(Align::Right);
    p.label(b, &f.moved(u - 0.12, 0.58, 0.054), "Exit", &t);
    p.label(b, &f.moved(u - 0.12, 0.37, 0.054), exit, &t);
    arrow(b, p, &f.moved(-u + 0.2, 0.64, 0.054));
    for x in [-u + 0.3, u - 0.3] {
        b.tube(
            p.steel,
            f.at(x, 0.8, 0.0),
            f.at(x, 1.7, 0.0),
            0.015,
            0.015,
            6,
            false,
        );
    }
}

/// Points up, to say straight ahead.
fn arrow(b: &mut Builder, p: &Palette, f: &Frame) {
    let w = p.sheeted(WHITE);
    b.rect(w, f, -0.014, 0.014, -0.07, 0.05, 0.0);
    b.tri(
        w,
        [
            f.at(-0.055, 0.02, 0.0),
            f.at(0.055, 0.02, 0.0),
            f.at(0.0, 0.09, 0.0),
        ],
    );
}

/// Glass boxes over the stairs at both ends of the hall.
fn pavilions(site: &mut Site) {
    let lib = site.lib;
    let p = &lib.palette;
    for (s, height, title) in [
        (82.0f32, 6.4, "Wewatta Pavilion"),
        (338.0, 6.9, "Chestnut Pavilion"),
    ] {
        let c = RIVER * s + NORTHEAST * 28.5;
        let z = site.ground(c, 1581.6);
        let plan = Plan::new(site, z);
        let (half, wide) = (6.0, 9.0);
        for fine in [true, false] {
            let b = if fine { &mut site.near } else { &mut site.far };
            let frame = p.painted(ALUMINUM);
            // Clockwise from the side toward Wynkoop Street.
            let corners = [
                (s - half, 28.5 + wide),
                (s - half, 28.5 - wide),
                (s + half, 28.5 - wide),
                (s + half, 28.5 + wide),
            ];
            for i in 0..4 {
                let (a, e) = (corners[i], corners[(i + 1) % 4]);
                let f = Frame::wall(plan.at(e.0, e.1, 0.0), plan.at(a.0, a.1, 0.0));
                let len = if i % 2 == 0 { wide * 2.0 } else { half * 2.0 };
                b.rect(p.clear, &f, 0.0, len, 0.15, height - 0.9, 0.0);
                b.bar(frame, &f, 0.0, len, 0.0, 0.2, -0.1, 0.1, 0);
                let n = (len / 1.5) as usize;
                for k in 0..=n {
                    let u = len * k as f32 / n as f32;
                    b.bar(
                        frame,
                        &f,
                        u - 0.04,
                        u + 0.04,
                        0.0,
                        height - 0.9,
                        -0.1,
                        0.1,
                        skip::CAPS,
                    );
                }
                for v in [2.5, height - 2.0] {
                    b.bar(frame, &f, 0.0, len, v - 0.04, v + 0.04, -0.08, 0.08, 0);
                }
                if fine {
                    // Louvers below the roof.
                    for k in 0..6 {
                        let v = height - 1.9 + k as f32 * 0.16;
                        b.bar(frame, &f, 0.0, len, v, v + 0.03, 0.02, 0.16, 0);
                    }
                }
                b.bar(
                    frame,
                    &f,
                    -0.8,
                    len + 0.8,
                    height - 0.9,
                    height - 0.3,
                    -0.2,
                    0.8,
                    0,
                );
                if i % 2 == 0 && fine {
                    let g = f.moved(len / 2.0, height - 1.75, 0.2);
                    b.bar(
                        p.painted(rgb(0xb9bdbe)),
                        &g,
                        -2.6,
                        2.6,
                        0.0,
                        0.8,
                        0.0,
                        0.06,
                        0,
                    );
                    b.rect(p.painted(BLACK), &g, -2.55, 2.55, 0.05, 0.75, 0.062);
                    let t = Text::new(Font::Sans, 0.21, WHITE).align(Align::Center);
                    p.label_within(
                        b,
                        &g.moved(0.0, 0.42, 0.064),
                        "UNION STATION BUS CONCOURSE",
                        &t,
                        4.8,
                    );
                    let t = Text::new(Font::Sans, 0.15, WHITE).align(Align::Center);
                    let line = format!("{title}  |  Gates B1 - B22");
                    p.label_within(b, &g.moved(0.0, 0.14, 0.064), &line, &t, 4.8);
                }
            }
            let white = p.painted(rgb(0xd5d8d7));
            let (s0, s1) = (
                [s - half - 0.6, s + half + 0.6],
                [28.5 - wide - 0.6, 28.5 + wide + 0.6],
            );
            plan.sheet(b, white, s0, s1, height - 0.3, true);
            plan.sheet(b, white, s0, s1, height - 0.9, false);
            for k in -2..=2 {
                let n = 28.5 + k as f32 * 3.2;
                let lamp = p.lamp(Lamp::Ceiling).into();
                plan.sheet(
                    b,
                    lamp,
                    [s - 4.0, s + 4.0],
                    [n - 0.06, n + 0.06],
                    height - 0.93,
                    false,
                );
            }
        }
    }
}

/// Concrete exhaust stacks in the 17th Street Gardens.
fn vents(site: &mut Site) {
    let lib = site.lib;
    let p = &lib.palette;
    for s in [172.0f32, 224.0, 253.0] {
        let c = RIVER * s + NORTHEAST * 33.0;
        let z = site.ground(c, 1581.6);
        let plan = Plan::new(site, z);
        for b in [&mut site.near, &mut site.far] {
            for (n, k) in [(33.0 + 1.6, true), (33.0 - 1.6, false)] {
                let f = plan.wall(if k { s - 2.6 } else { s + 2.6 }, n, k);
                let wall = Skin::from(Surface::ConcreteWall);
                b.rect(wall, &f, 0.0, 5.2, -0.3, 3.4, 0.0);
                for i in 0..5 {
                    let u = i as f32;
                    let rib = [
                        f.at(u, 0.2, 0.05),
                        f.at(u + 0.14, 0.2, 0.05),
                        f.at(u + 1.14, 3.2, 0.05),
                        f.at(u + 1.0, 3.2, 0.05),
                    ];
                    b.quad(wall.shaded(1.1), rib);
                }
                let f = Frame::wall(f.at(5.2, 0.0, 0.0), f.at(5.2, 0.0, -3.2));
                b.rect(wall, &f, 0.0, 3.2, -0.3, 3.4, 0.0);
            }
            plan.sheet(
                b,
                Skin::from(p.void),
                [s - 2.6, s + 2.6],
                [31.4, 34.6],
                3.3,
                true,
            );
        }
    }
}

/// Height of the roof above the platforms at (`w`, `v`), each from -1 to 1
/// across and along the hall.
fn rise(w: f32, v: f32) -> f32 {
    let crown = 3.0 + 12.5 * v.abs().powf(1.7);
    5.0 + crown * (1.0 - w * w).max(0.0).powf(0.62)
}

/// Half width and half length of the opening.
const OPENING: Vec2 = Vec2::new(0.6, 0.66);

fn roof(site: &mut Site) {
    let plan = Plan::new(site, TRACK_LEVEL);
    let lib = site.lib;
    let p = &lib.palette;
    let at = |w: f32, v: f32, lift: f32| {
        plan.at(
            ROOF.0.x + w * ROOF.1.x,
            ROOF.0.y + v * ROOF.1.y,
            rise(w, v) + lift,
        )
    };
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        let fabric = p.painted(FABRIC);
        let under = p.painted(rgb(0xe6e2d6));
        let steel = p.painted(STEEL);
        // Rings from the opening out to the edge.
        let (around, rings) = if fine { (96, 9) } else { (32, 3) };
        let point = |i: usize, j: usize, lift: f32| {
            let a = TAU * i as f32 / around as f32;
            let d = Vec2::from_angle(a);
            let hole = d * OPENING;
            let m = d.abs().max_element();
            let edge = d / m;
            let q = hole.lerp(edge, j as f32 / rings as f32);
            at(q.x, q.y, lift)
        };
        for i in 0..around {
            for j in 0..rings {
                let q = [
                    point(i, j, 0.0),
                    point(i, j + 1, 0.0),
                    point(i + 1, j + 1, 0.0),
                    point(i + 1, j, 0.0),
                ];
                // `s` and `n` are a left-handed pair.
                b.quad(fabric, [q[1], q[0], q[3], q[2]]);
                b.quad(under, q.map(|v| v - Vec3::Z * 0.04));
            }
        }
        let sides = if fine { 8 } else { 4 };
        let rim: Vec<Vec3> = (0..=around).map(|i| point(i, 0, -0.1)).collect();
        b.pipe(steel, &rim, 0.3, sides);
        // Arched trusses across the hall, below the fabric.
        for k in 0..13 {
            let v = -1.0 + k as f32 / 6.0;
            let open = 1.0 - (v / OPENING.y).powi(2);
            let gap = if open > 0.0 {
                OPENING.x * open.sqrt()
            } else {
                0.0
            };
            let spans: &[(f32, f32)] = if gap > 0.0 {
                &[(-1.0, -gap), (gap, 1.0)]
            } else {
                &[(-1.0, 1.0)]
            };
            for &(a, z) in spans {
                let n = (((z - a) * if fine { 14.0 } else { 5.0 }).ceil() as usize).max(3);
                let on = |i: f32, lift: f32| at(a + (z - a) * i / n as f32, v, lift);
                let top: Vec<Vec3> = (0..=n).map(|i| on(i as f32, -0.2)).collect();
                let low: Vec<Vec3> = (0..=n)
                    .map(|i| {
                        let t = i as f32 / n as f32;
                        // The truss is deepest in the middle of its span.
                        on(i as f32, -0.35 - 1.1 * (t * PI).sin().max(0.0).sqrt())
                    })
                    .collect();
                b.pipe(steel, &top, 0.13, sides);
                b.pipe(steel, &low, 0.16, sides);
                if fine {
                    for i in 0..n {
                        let (x, y) = if i % 2 == 0 {
                            (low[i], top[i + 1])
                        } else {
                            (top[i], low[i + 1])
                        };
                        b.tube(steel, x, y, 0.06, 0.06, 5, false);
                    }
                }
            }
            // Curved legs that lean out from the platforms.
            for w in [-1.0f32, 1.0] {
                let foot = plan.at(
                    ROOF.0.x + w * (ROOF.1.x - 0.4),
                    ROOF.0.y + v * ROOF.1.y,
                    0.0,
                );
                let mid = foot + Vec3::Z * 2.9 + (RIVER * w * 0.5).extend(0.0);
                b.pipe(steel, &[foot, mid, at(w, v, -0.2)], 0.24, sides);
                b.pipe(steel, &[foot, at(w * 0.86, v, -0.9)], 0.17, sides);
                b.tube(p.steel, foot, foot + Vec3::Z * 0.45, 0.3, 0.3, 12, true);
            }
        }
        // Purlins along the hall.
        for w in [-0.8f32, -0.93, 0.8, 0.93] {
            let n = if fine { 36 } else { 12 };
            let line: Vec<Vec3> = (0..=n)
                .map(|i| at(w, -1.0 + 2.0 * i as f32 / n as f32, -0.15))
                .collect();
            b.pipe(steel, &line, 0.07, sides.min(6));
        }
        for v in [-1.0f32, 1.0] {
            let n = if fine { 40 } else { 12 };
            let line: Vec<Vec3> = (0..=n)
                .map(|i| at(-1.0 + 2.0 * i as f32 / n as f32, v, 0.0))
                .collect();
            b.pipe(steel, &line, 0.22, sides);
        }
    }
    // White lights wash the fabric from below.
    for k in 0..7 {
        for w in [-0.82f32, 0.82] {
            let v = -0.9 + k as f32 * 0.3;
            let at = (RIVER * (ROOF.0.x + w * ROOF.1.x) + NORTHEAST * (ROOF.0.y + v * ROOF.1.y))
                .extend(TRACK_LEVEL + 3.6);
            let light = Light::spot(
                at.as_dvec3(),
                Vec3::Z,
                kelvin(4200.0),
                2600.0,
                26.0,
                0.7,
                1.35,
            );
            site.light(light);
        }
    }
}

/// Bumping posts, track numbers, and cable fences where the tracks end.
fn endings(site: &mut Site) {
    let lib = site.lib;
    let p = &lib.palette;
    let plan = Plan::new(site, TRACK_LEVEL);
    for (track, s, n) in ENDINGS {
        let f = plan.wall(s, n, true);
        let b = &mut site.near;
        let yellow = p.painted(rgb(0xe8b81f));
        let post = f.moved(0.0, -1.25, 1.6);
        for u in [-0.72, 0.72] {
            b.pipe(
                yellow,
                &[post.at(u, 0.0, 1.6), post.at(u * 0.35, 1.25, 0.0)],
                0.07,
                6,
            );
            b.pipe(
                yellow,
                &[post.at(u, 0.0, -1.2), post.at(u * 0.35, 1.2, 0.0)],
                0.07,
                6,
            );
        }
        b.bar(yellow, &post, -0.4, 0.4, 0.95, 1.45, -0.1, 0.16, 0);
        b.bar(p.painted(BLACK), &post, -0.3, 0.3, 1.0, 1.4, 0.16, 0.24, 0);
        // The fence faces riders on the concourse side.
        let g = f.flipped().moved(0.0, 0.0, 0.3);
        let white = p.painted(STEEL);
        for u in [-2.1, -0.7, 0.7, 2.1] {
            b.tube(
                white,
                g.at(u, 0.0, 0.0),
                g.at(u, 1.1, 0.0),
                0.03,
                0.03,
                8,
                true,
            );
        }
        for i in 0..7 {
            let v = 0.15 + i as f32 * 0.15;
            b.tube(
                p.steel,
                g.at(-2.1, v, 0.0),
                g.at(2.1, v, 0.0),
                0.006,
                0.006,
                3,
                false,
            );
        }
        let q = g.moved(0.0, 0.35, 0.04);
        b.bar(p.painted(BLACK), &q, -0.34, 0.34, 0.0, 0.72, 0.0, 0.02, 0);
        let t = Text::new(Font::Sans, 0.12, WHITE).align(Align::Center);
        p.label(b, &q.moved(0.0, 0.52, 0.022), "TRACK", &t);
        let t = Text::new(Font::Sans, 0.36, WHITE).align(Align::Center);
        p.label(b, &q.moved(0.0, 0.1, 0.022), &track.to_string(), &t);
        site.far
            .bar(p.painted(BLACK), &q, -0.34, 0.34, 0.0, 0.72, 0.0, 0.02, 0);
    }
}
