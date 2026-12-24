//! Union Station's bus concourse, its pavilions, and the train hall's roof.
//! Distances run along 17th Street (`s`, toward the river) and along the
//! tracks (`n`, northeast).

use std::f32::consts::PI;

use glam::{DVec2, Quat, Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::Building;
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;

use super::stops;
use crate::clocks::Style;
use crate::kit::{Builder, Color, Frame, Skin, WHITE, bounding_box, rgb, ring, skip};
use crate::letters::raised;
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use crate::paving::BANDS;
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
/// Ceiling over the walk where buses board.
const LANES: f32 = 4.75;
/// Wewatta Street, which crosses above.
const STREET: f32 = 1581.6;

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
const STEEL: Color = rgb(0xe9ebe9);

fn along(p: Vec2) -> Vec2 {
    Vec2::new(p.dot(RIVER), p.dot(NORTHEAST))
}

/// In the bus concourse, or the bus lanes on either side.
pub(super) fn inside(p: Vec2) -> bool {
    let q = along(p);
    (ENDS[0] - 8.0..ENDS[1] + 8.0).contains(&q.x) && (10.0..48.0).contains(&q.y)
}

/// On the floor of the bus concourse or of the bus lanes, below the street.
pub(super) fn below(at: Vec3) -> bool {
    inside(at.truncate()) && at.z < FLOOR + 3.0
}

/// Raises street furniture which landed in a bus lane to the street above.
pub(super) fn street(at: Vec3) -> Vec3 {
    match below(at) {
        true => at.with_z(STREET),
        false => at,
    }
}

/// Whether the hall opens onto the bus lane there, so that no tunnel wall
/// belongs between them.
pub(super) fn opens(p: Vec2) -> bool {
    let q = along(p);
    (ENDS[0]..ENDS[1]).contains(&q.x) && (CURBS[0] - 1.0..CURBS[1] + 1.0).contains(&q.y)
}

/// Top of the concourse's ceiling, if a platform crosses above.
pub(super) fn roof(outline: &[Vec2]) -> Option<f32> {
    let (lo, hi) = outline
        .iter()
        .map(|&p| along(p))
        .fold((Vec2::MAX, Vec2::MIN), |(lo, hi), q| (lo.min(q), hi.max(q)));
    let over = lo.x < ENDS[1] + 8.0 && hi.x > ENDS[0] - 8.0 && lo.y < 48.0 && hi.y > 10.0;
    over.then_some(FLOOR + 5.4)
}

/// Whether a platform is the narrow one between tracks 4 and 5, which only
/// Amtrak's crews use.
pub(super) fn crew(center: Vec2, half: Vec2) -> bool {
    half.y < 2.0 && (along(center) - ROOF.0).abs().cmplt(ROOF.1).all()
}

/// Whether models here take the place of a building.
pub(super) fn replaces(b: &Building) -> bool {
    let (c, _, _) = bounding_box(&ring(&b.footprint.outer));
    let q = along(c);
    let roof = (q - ROOF.0).abs().cmplt(ROOF.1 + Vec2::splat(4.0)).all();
    let vents = (150.0..330.0).contains(&q.x) && (24.0..40.0).contains(&q.y);
    let (hall, small) = (b.name.as_deref(), b.height < 24.0 && b.name.is_none());
    matches!(hall, Some("Union Station Pavilion" | "Chestnut Pavilion"))
        || small && (roof || vents)
        || portal(b)
        || lockers(b)
}

/// Whether a building is the roof over the mouth of the ramp to 18th Street.
fn portal(b: &Building) -> bool {
    let (c, _, _) = bounding_box(&ring(&b.footprint.outer));
    b.name.is_none() && along(c).distance(Vec2::new(381.5, 79.4)) < 4.0
}

/// Whether a building is a row of bike lockers beside the ramp.
fn lockers(b: &Building) -> bool {
    let (c, _, half) = bounding_box(&ring(&b.footprint.outer));
    let q = along(c);
    b.name.is_none()
        && b.height < 5.0
        && half.min_element() < 2.0
        && half.max_element() > 4.0
        && (378.0..440.0).contains(&q.x)
        && (74.0..125.0).contains(&q.y)
}

pub(super) fn build(site: &mut Site) {
    let middle = RIVER * 220.0 + NORTHEAST * 29.0;
    if TileId::containing(middle.as_dvec2()) != site.input.tile.id {
        return;
    }
    hall(site);
    pavilions(site);
    vents(site);
    for wide in [[6.9, 18.1], [39.9, 51.1]] {
        lids(site, wide);
    }
    endings(site);
    let buildings = &site.input.tile.buildings;
    for b in buildings.iter().filter(|b| portal(b)) {
        ramp_roof(site, b);
    }
    for b in buildings.iter().filter(|b| lockers(b)) {
        locker_row(site, b);
    }
}

/// Walls between the hall and the bus lanes, and at both ends.
pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    let middle = RIVER * 220.0 + NORTHEAST * 29.0;
    if TileId::containing(middle.as_dvec2()) != tile {
        return Vec::new();
    }
    let at = |s: usize, n: usize| RIVER * ENDS[s] + NORTHEAST * WALLS[n];
    let ring = [at(0, 0), at(1, 0), at(1, 1), at(0, 1)];
    let z = [FLOOR, FLOOR + CEILING];
    let side = |i: usize| super::solid(ring[i], ring[(i + 1) % 4], 0.2, z);
    (0..4).map(side).collect()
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
    let mut times = Vec::new();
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
            plan.sheet(b, over, ENDS, span(curb, wall), LANES, false);
            // Soffit over the doors, and yellow glass tile above.
            let inner = WALLS[k] + 2.3 * sign;
            let white = p.flat(rgb(0xe9e8e2));
            plan.sheet(b, white, ENDS, span(WALLS[k], inner), SOFFIT, false);
            let f = plan.wall(if k == 0 { ENDS[0] } else { ENDS[1] }, inner, k == 0);
            tiles(b, p, &f, ENDS[1] - ENDS[0], fine);
        }
        ceiling(b, p, &plan, fine);
        for (gates, k) in [(WEST, 0), (EAST, 1)] {
            wall(b, p, &plan, &gates, k, fine);
        }
        times = ends(b, p, &plan);
        b.sky = sky;
    }
    let text = Text::new(Font::Sans, 0.05, rgb(0x23272b)).align(Align::Right);
    for wall in times.chunks(times.len() / 2) {
        site.clock(wall.to_vec(), Style::Print(text));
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
            r: NORTHEAST.extend(0.0),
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
        for (n, z, power) in [(29.0, 4.4, 900.0), (15.6, 4.4, 260.0), (42.4, 4.4, 260.0)] {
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
    out.offer(item, at, Quat::from_rotation_z(heading));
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
    let white = p.flat(rgb(0xeeede8));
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
                plan.sheet(
                    b,
                    k,
                    [s, s + 1.2],
                    [n - 0.08, n + 0.08],
                    LANES - 0.05,
                    false,
                );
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

/// The walls at both ends.  Returns where their screens show the time.
fn ends(b: &mut Builder, p: &Palette, plan: &Plan) -> Vec<Frame> {
    let mut times = Vec::new();
    for (s, k) in [(ENDS[0], 1.0f32), (ENDS[1], -1.0)] {
        let f = Frame {
            o: plan.at(s, 29.0, 0.0),
            r: (-NORTHEAST * k).extend(0.0),
            up: Vec3::Z,
            n: (RIVER * k).extend(0.0),
        };
        let half = (WALLS[1] - WALLS[0]) / 2.0;
        b.rect(p.painted(GRAY), &f, -half, half, 0.0, 5.4, 0.0);
        // The back faces buses which turn past the end of the hall.  The tunnel's
        // floor and ceiling leave gaps up to there.
        let back = f.flipped().moved(0.0, 0.0, 0.25);
        let wall = Skin::from(Surface::ConcreteWall).shaded(0.75);
        b.rect(wall, &back, -half, half, -0.1, 5.4, 0.0);
        let gap = [s.min(s - 5.8 * k), s.max(s - 5.8 * k)];
        let concrete = Skin::from(Surface::Sidewalk).shaded(0.8);
        plan.sheet(b, concrete, gap, CURBS, -0.03, true);
        plan.sheet(b, wall, gap, CURBS, LANES + 0.1, false);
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
                p.lamp(Lamp::Screen),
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
            let t = Text::new(Font::Sans, 0.05, rgb(0xb0303a)).align(Align::Right);
            p.label(b, &f.moved(u + 0.37, 3.81, 0.104), "Bus Concourse", &t);
            times.push(f.moved(u + 0.37, 3.72, 0.104));
            for r in 0..9 {
                let v = 3.5 - r as f32 * 0.12;
                let ink = p.sheeted(rgb(0x40454b));
                b.rect(ink, &f, u - 0.37, u - 0.27, v, v + 0.035, 0.104);
                b.rect(ink, &f, u - 0.2, u + 0.1, v, v + 0.03, 0.104);
                b.rect(ink, &f, u + 0.24, u + 0.37, v, v + 0.035, 0.104);
            }
        }
    }
    times
}

/// White table of departures.
fn screen(b: &mut Builder, p: &Palette, f: &Frame, gate: &str, stop: Option<&super::Stop>) {
    let (w, h) = (1.1, 0.64);
    let u = w / 2.0;
    b.bar(p.painted(BLACK), f, -u, u, 0.0, h, 0.0, 0.07, 0);
    let f = f.moved(0.0, 0.0, 0.072);
    b.rect(
        p.lamp(Lamp::Screen),
        &f,
        -u + 0.03,
        u - 0.03,
        0.03,
        h - 0.03,
        0.0,
    );
    let t = Text::new(Font::Sans, 0.055, rgb(0x33383d)).align(Align::Left);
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
    let t = Text::new(Font::Sans, 0.045, rgb(0x23272b)).align(Align::Left);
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
    let t = Text::new(Font::Sans, 0.13, WHITE).align(Align::Left);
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

/// A white vault on two rows of columns, over a glass box.
struct Shed {
    /// Corners of the roof along the hall.  The ends bow out from there.
    ends: [f32; 2],
    bow: f32,
    middle: f32,
    /// Half width of the roof at each end.
    half: [f32; 2],
    /// Height of the roof at the sides and in the middle.
    rise: [f32; 2],
    title: Option<&'static str>,
}

const SHEDS: [Shed; 3] = [
    Shed {
        ends: [71.3, 88.4],
        bow: 0.0,
        middle: 28.4,
        half: [6.6, 8.8],
        rise: [5.9, 6.9],
        title: None,
    },
    Shed {
        ends: [158.4, 186.6],
        bow: 2.4,
        middle: 28.7,
        half: [7.1, 7.1],
        rise: [4.1, 6.25],
        title: Some("WEWATTA"),
    },
    Shed {
        ends: [319.7, 348.4],
        bow: 2.4,
        middle: 28.8,
        half: [6.5, 6.5],
        rise: [4.1, 6.25],
        title: Some("CHESTNUT"),
    },
];

/// Skylights over the hall, as their middle and half length.
const SKYLIGHTS: [(f32, f32); 7] = [
    (223.5, 1.35),
    (233.0, 1.35),
    (241.9, 1.35),
    (252.7, 3.0),
    (263.0, 1.35),
    (272.2, 1.35),
    (281.0, 1.35),
];
const SKYLIGHT_WIDTH: [f32; 2] = [24.6, 32.4];

/// Exhaust shafts beside the skylights, as middle, half size, and height.
const VENTS: [(Vec2, Vec2, f32); 2] = [
    (Vec2::new(254.0, 35.0), Vec2::new(4.2, 2.6), 3.0),
    (Vec2::new(223.4, 34.2), Vec2::new(1.75, 1.75), 3.4),
];

/// Whether pavers in bands of four colors cover the walks there, from the
/// trains to Chestnut Place.
pub(crate) fn paved(p: DVec2) -> bool {
    let q = along(p.as_vec2());
    (147.0..356.0).contains(&q.x) && (13.5..56.0).contains(&q.y)
}

/// Texture coordinates of the pavers, whose bands run along the tracks.
pub(crate) fn uv(p: DVec2) -> Vec2 {
    along(p.as_vec2()) / BANDS
}

/// Between a pavilion's doors and the curb, where people walk.
pub(super) fn doorway(p: Vec2) -> bool {
    let q = along(p);
    SHEDS.iter().filter(|h| h.title.is_some()).any(|h| {
        (h.ends[0] - 9.0..h.ends[1] + 9.0).contains(&q.x) && (q.y - h.middle).abs() < h.half[1]
    })
}

/// Around Chestnut Place, where low concrete seats edge the flower beds.
pub(crate) fn beds(p: Vec2) -> bool {
    let q = along(p);
    (310.0..430.0).contains(&q.x) && (-20.0..95.0).contains(&q.y)
}

/// Under a pavilion's roof, or in a skylight, where surveys put trees.
pub(super) fn roofed(p: Vec2) -> bool {
    let q = along(p);
    let shed = SHEDS.iter().any(|h| {
        (h.ends[0] - 2.0..h.ends[1] + 2.0).contains(&q.x)
            && (q.y - h.middle).abs() < h.half[1] + 0.8
    });
    let glass = (SKYLIGHT_WIDTH[0] - 0.5..SKYLIGHT_WIDTH[1] + 0.5).contains(&q.y)
        && SKYLIGHTS.iter().any(|s| (q.x - s.0).abs() < s.1 + 0.5);
    let vent = |v: &(Vec2, Vec2, f32)| (q - v.0).abs().cmplt(v.1 + 0.5).all();
    shed || glass || VENTS.iter().any(vent)
}

impl Shed {
    fn half(&self, t: f32) -> f32 {
        self.half[0] + (self.half[1] - self.half[0]) * (t * 1.8).min(1.0)
    }

    /// Point under the roof, `t` along the hall and `x` across, -1 to 1.
    fn at(&self, plan: &Plan, t: f32, x: f32, drop: f32) -> Vec3 {
        let arch = 1.0 - x * x;
        let [a, z] = [
            self.ends[0] - self.bow * arch,
            self.ends[1] + self.bow * arch,
        ];
        plan.at(
            a + (z - a) * t,
            self.middle + self.half(t) * x,
            self.rise[0] + (self.rise[1] - self.rise[0]) * arch - drop,
        )
    }
}

fn pavilions(site: &mut Site) {
    for shed in &SHEDS {
        pavilion(site, shed);
    }
}

fn pavilion(site: &mut Site, shed: &Shed) {
    let lib = site.lib;
    let p = &lib.palette;
    let middle = (shed.ends[0] + shed.ends[1]) / 2.0;
    let c = RIVER * middle + NORTHEAST * shed.middle;
    let z = site.ground(c, 1581.4);
    let plan = Plan::new(site, z);
    let deep = if shed.bow > 0.0 { 3.4 } else { 3.0 };
    let (s0, s1) = (shed.ends[0] + deep, shed.ends[1] - deep);
    let wide = if shed.title.is_some() { 4.62f32 } else { 3.8 };
    // Under the vault at the side walls of the box.
    let eave = {
        let x = wide / shed.half[1];
        shed.rise[0] + (shed.rise[1] - shed.rise[0]) * (1.0 - x * x) - 0.12
    };
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        // Steel under the bright roof is as light as the fabric.
        let white = Skin::new(p.fabric, rgb(0xeceae2));
        let cloth = Skin::new(p.fabric, rgb(0xdedacd));
        let (n, m) = if fine { (18, 6) } else { (8, 1) };
        let cell = |i: i32, j: i32| (j as f32 / m as f32, i as f32 / n as f32 * 2.0 - 1.0);
        for i in 0..n {
            for j in 0..m {
                let q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(i, j)| cell(i, j));
                b.quad(cloth, q.map(|(t, x)| shed.at(&plan, t, x, 0.0)));
            }
        }
        let sides = if fine { 10 } else { 5 };
        let edge = |t: f32| -> Vec<Vec3> {
            (0..=n)
                .map(|i| shed.at(&plan, t, i as f32 / n as f32 * 2.0 - 1.0, 0.1))
                .collect()
        };
        b.pipe(white, &edge(0.0), 0.12, sides);
        b.pipe(white, &edge(1.0), 0.12, sides);
        for x in [-1.0f32, 1.0] {
            let line: Vec<Vec3> = (0..=6)
                .map(|k| shed.at(&plan, k as f32 / 6.0, x, 0.1))
                .collect();
            b.pipe(white, &line, 0.12, sides);
        }
        let bays = 6;
        for k in 0..=bays {
            let t = 0.05 + 0.9 * k as f32 / bays as f32;
            if fine {
                let rib: Vec<Vec3> = (0..=n)
                    .map(|i| shed.at(&plan, t, i as f32 / n as f32 * 2.0 - 1.0, 0.26))
                    .collect();
                b.pipe(white, &rib, 0.09, 8);
            }
            for x in [-0.92f32, 0.92] {
                let top = shed.at(&plan, t, x, 0.2);
                let foot = top.with_z(plan.z);
                b.tube(white, foot, top, 0.15, 0.15, sides, false);
                if fine {
                    let pad = plan.wall(0.0, 0.0, true);
                    let pad = Frame { o: foot, ..pad };
                    let concrete = Surface::ConcreteWall;
                    b.bar(concrete, &pad, -0.3, 0.3, -0.1, 0.12, -0.3, 0.3, 0);
                    for reach in [-0.07f32, 0.07] {
                        let t = (t + reach).clamp(0.01, 0.99);
                        let high = shed.at(&plan, t, x * 0.6, 0.12);
                        b.tube(white, foot.lerp(top, 0.7), high, 0.05, 0.05, 6, false);
                    }
                }
            }
        }
        // The box: glass between slim white mullions.
        let long = s1 - s0;
        for k in [true, false] {
            let from = if k { s0 } else { s1 };
            let f = plan.wall(from, shed.middle + if k { wide } else { -wide }, k);
            b.rect(p.clear, &f, 0.0, long, 0.25, eave, 0.0);
            b.bar(
                Surface::ConcreteWall,
                &f,
                0.0,
                long,
                0.0,
                0.25,
                -0.12,
                0.1,
                0,
            );
            let n = (long / 1.6) as i32;
            for i in 0..=n {
                let u = long * i as f32 / n as f32;
                b.bar(
                    white,
                    &f,
                    u - 0.035,
                    u + 0.035,
                    0.25,
                    eave,
                    -0.1,
                    0.05,
                    skip::CAPS,
                );
            }
            for v in [1.15, 2.1, 3.0, HEAD] {
                b.bar(
                    white,
                    &f,
                    0.0,
                    long,
                    v - 0.03,
                    v + 0.03,
                    -0.08,
                    0.05,
                    skip::ENDS,
                );
            }
        }
        for (s, turn) in [(s0, -1.0f32), (s1, 1.0)] {
            let f = Frame {
                o: plan.at(s, shed.middle, 0.0),
                r: (-NORTHEAST * turn).extend(0.0),
                up: Vec3::Z,
                n: (RIVER * turn).extend(0.0),
            };
            entrance(b, p, &f, shed, wide, fine);
            if fine {
                for i in 0..8 {
                    let g = f.moved(-5.25 + 1.5 * i as f32, 0.0, deep + 0.4);
                    if shed.title.is_some() {
                        b.tube(white, g.o, g.at(0.0, 1.05, 0.0), 0.11, 0.11, 12, true);
                    }
                }
                name(b, p, &f, shed.title);
            }
        }
        // Rails around the stairs down to the gates.
        let dark = p.painted(rgb(0x4a4c4e));
        let (a, e) = (middle - long * 0.32, middle + long * 0.32);
        plan.sheet(
            b,
            Skin::from(p.void),
            [a, e],
            [shed.middle - 1.7, shed.middle + 1.7],
            0.02,
            true,
        );
        for k in [true, false] {
            let from = if k { a } else { e };
            let f = plan.wall(from, shed.middle + if k { 1.7 } else { -1.7 }, k);
            b.bar(dark, &f, 0.0, e - a, 0.0, 0.45, -0.1, 0.1, 0);
            b.bar(p.steel, &f, 0.0, e - a, 1.02, 1.07, -0.03, 0.03, 0);
            b.rect(p.clear, &f, 0.0, e - a, 0.45, 1.02, 0.0);
        }
        for k in 0..5 {
            let s = s0 + long * (k as f32 + 0.5) / 5.0;
            for n in [-2.7f32, 2.7] {
                let at = shed.middle + n;
                plan.sheet(
                    b,
                    p.lamp(Lamp::Ceiling).into(),
                    [s - 0.6, s + 0.6],
                    [at - 0.06, at + 0.06],
                    eave - 0.2,
                    false,
                );
            }
        }
    }
    for k in 0..3 {
        let s = s0 + (s1 - s0) * (k as f32 + 0.5) / 3.0;
        let at = (RIVER * s + NORTHEAST * shed.middle).extend(z + 3.4);
        // Fixed lamps would leave the vault above them dark.
        site.out
            .always
            .push(Light::point(at.as_dvec3(), kelvin(3000.0), 700.0, 14.0));
    }
}

/// Top of the glass over the doors.
const HEAD: f32 = 4.18;

/// Two pairs of sliding doors, glass above them, and louvers up to the roof.
fn entrance(b: &mut Builder, p: &Palette, f: &Frame, shed: &Shed, wide: f32, fine: bool) {
    /// Top of the doors' header, and of the leaves below.
    const DOORS: [f32; 2] = [2.38, 2.14];
    const RAIL: f32 = 3.24;
    let white = Skin::new(p.fabric, rgb(0xf4f3ee));
    let k = wide / 4.62;
    let (inner, outer) = (0.95 * k, 4.0 * k);
    b.rect(p.clear, f, -wide, wide, 0.05, HEAD, 0.0);
    let post = |b: &mut Builder, u: f32, half: f32, v: [f32; 2], d: f32| {
        b.bar(
            white,
            f,
            u - half,
            u + half,
            v[0],
            v[1],
            -0.1,
            d,
            skip::CAPS,
        );
    };
    for side in [-1.0f32, 1.0] {
        post(b, side * (wide - 0.05), 0.05, [0.0, HEAD], 0.06);
        for u in [inner, outer] {
            post(b, side * u, 0.055, [0.0, DOORS[0]], 0.12);
        }
        let mut ends = [side * inner, side * outer];
        ends.sort_by(f32::total_cmp);
        let [a, z] = ends;
        b.bar(white, f, a, z, DOORS[1], DOORS[0], -0.1, 0.16, 0);
        b.bar(p.steel, f, a, z, 0.0, 0.02, -0.1, 0.12, 0);
        // The middle leaf slides in front of the outer two.
        let leaf = (z - a) / 3.0;
        for i in 0..if fine { 3 } else { 0 } {
            let u = a + leaf * i as f32;
            let d = if i == 1 { 0.1 } else { 0.05 };
            let g = f.moved(0.0, 0.0, d);
            for u in [u + 0.045, u + leaf - 0.045] {
                b.bar(
                    white,
                    &g,
                    u - 0.045,
                    u + 0.045,
                    0.03,
                    DOORS[1],
                    -0.04,
                    0.0,
                    skip::CAPS,
                );
            }
            for (v, high) in [(0.03, 0.12), (1.03, 0.08), (DOORS[1] - 0.09, 0.09)] {
                b.bar(white, &g, u, u + leaf, v, v + high, -0.035, -0.005, 0);
            }
        }
        // Sensor over the doors.
        let mid = (a + z) / 2.0;
        b.bar(
            p.painted(BLACK),
            f,
            mid - 0.12,
            mid + 0.12,
            2.23,
            2.29,
            0.16,
            0.2,
            0,
        );
    }
    for (a, z) in [(-wide, -outer), (-inner, inner), (outer, wide)] {
        b.bar(
            Surface::ConcreteWall,
            f,
            a,
            z,
            0.0,
            0.2,
            -0.12,
            0.08,
            skip::ENDS,
        );
        for (v, half) in [(0.23, 0.03), (1.25, 0.03), (DOORS[0] - 0.06, 0.06)] {
            b.bar(white, f, a, z, v - half, v + half, -0.08, 0.06, skip::ENDS);
        }
    }
    b.bar(
        white,
        f,
        -wide,
        wide,
        RAIL - 0.03,
        RAIL + 0.03,
        -0.08,
        0.1,
        0,
    );
    b.bar(
        white,
        f,
        -wide,
        wide,
        HEAD - 0.05,
        HEAD + 0.05,
        -0.08,
        0.08,
        0,
    );
    if fine {
        for u in [-2.31, -0.92, 0.0, 0.92, 2.31] {
            b.bar(
                p.painted(rgb(0x2b3238)),
                f,
                u * k - 0.015,
                u * k + 0.015,
                DOORS[0],
                HEAD,
                -0.05,
                0.012,
                skip::CAPS,
            );
        }
    }
    let arch = |v: f32| {
        let k = 1.0 - (v + 0.2 - shed.rise[0]) / (shed.rise[1] - shed.rise[0]);
        (k.max(0.0).sqrt() * shed.half[1]).min(wide)
    };
    let blade = Skin::new(p.fabric, rgb(0xe6e2d6));
    let step = if fine { 0.12 } else { 0.4 };
    let mut v = HEAD + 0.08;
    while v < shed.rise[1] - 0.3 {
        let half = arch(v + step * 0.3);
        b.bar(blade, f, -half, half, v, v + step * 0.6, -0.06, 0.05, 0);
        b.rect(p.painted(rgb(0x77766e)), f, -half, half, v, v + step, -0.05);
        v += step;
    }
    if fine {
        for u in [-0.5f32, 0.0, 0.5] {
            post(b, u * wide, 0.05, [HEAD, shed.rise[1] - 0.25], 0.08);
        }
        let rim: Vec<Vec3> = (-8..=8)
            .map(|i| {
                let u = wide * i as f32 / 8.0;
                let drop = (shed.rise[1] - shed.rise[0]) * (u / shed.half[1]).powi(2);
                f.at(u, shed.rise[1] - 0.2 - drop, 0.02)
            })
            .collect();
        b.pipe(white, &rim, 0.07, 6);
    }
}

/// White front of a bus or a train on a colored disc of radius `r`.
fn symbol(b: &mut Builder, p: &Palette, f: &Frame, r: f32, train: bool) {
    let color = if train { 0x2f6b47 } else { 0x1f69ad };
    let color = p.painted(rgb(color));
    b.disc(color, f.at(0.0, 0.0, 0.01), f.n, r, 28);
    let mut mark = |s: Skin, [a, z]: [f32; 2], [lo, hi]: [f32; 2], d: f32| {
        b.rect(s, f, a * r, z * r, lo * r, hi * r, 0.01 + d);
    };
    let white = p.painted(WHITE);
    if train {
        mark(white, [-0.16, 0.16], [0.5, 0.72], 0.002);
        mark(white, [-0.36, 0.36], [-0.42, 0.52], 0.002);
        mark(color, [-0.24, 0.24], [0.02, 0.32], 0.004);
        mark(color, [-0.24, -0.12], [-0.3, -0.18], 0.004);
        mark(color, [0.12, 0.24], [-0.3, -0.18], 0.004);
        mark(white, [-0.5, 0.5], [-0.62, -0.52], 0.002);
    } else {
        mark(white, [-0.48, 0.48], [-0.42, 0.6], 0.002);
        mark(color, [-0.3, 0.3], [0.42, 0.5], 0.004);
        mark(color, [-0.38, 0.38], [-0.08, 0.34], 0.004);
        mark(color, [-0.38, -0.24], [-0.3, -0.2], 0.004);
        mark(color, [0.24, 0.38], [-0.3, -0.2], 0.004);
        mark(white, [-0.4, -0.22], [-0.6, -0.42], 0.002);
        mark(white, [0.22, 0.4], [-0.6, -0.42], 0.002);
    }
}

/// The name in black letters on the rail over the doors, and a post with
/// directions between them.
fn name(b: &mut Builder, p: &Palette, f: &Frame, title: Option<&str>) {
    let Some(title) = title else {
        let g = f.moved(0.0, 3.2, 0.1);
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
        let g = g.moved(0.0, 0.42, 0.064);
        p.label_within(b, &g, "UNION STATION BUS CONCOURSE", &t, 4.8);
        let t = Text::new(Font::Sans, 0.15, WHITE).align(Align::Center);
        let g = g.moved(0.0, -0.28, 0.0);
        p.label_within(b, &g, "Gates B1 - B22", &t, 4.8);
        return;
    };
    let trains = title == "WEWATTA";
    let black = Skin::new(p.matte, BLACK);
    let g = f.moved(0.0, 3.27, 0.0);
    b.bar(p.steel, &g, -2.5, 2.4, -0.05, 0.0, 0.1, 0.13, 0);
    let first = if trains { [-2.4, -0.5] } else { [-2.37, -0.1] };
    for (u, text) in [(first, title), ([0.5, 2.28], "PAVILION")] {
        raised(b, [black; 2], &g, (Font::Sans, 0.21), u, [0.07, 0.11], text);
    }
    if trains {
        symbol(b, p, &g.moved(-0.21, 0.17, 0.1), 0.18, true);
    }
    symbol(b, p, &g.moved(0.21, 0.17, 0.1), 0.18, false);

    let g = f.moved(0.0, 0.0, 0.35);
    b.tube(p.steel, g.o, g.at(0.0, 0.45, 0.0), 0.05, 0.05, 8, false);
    b.bar(
        p.painted(rgb(0xc9cdce)),
        &g,
        -0.245,
        0.245,
        0.4,
        2.27,
        -0.04,
        0.04,
        0,
    );
    // The panel's head and foot curve down to the right.
    let panel: Vec<f32> = (0..=6).map(|i| -0.205 + 0.41 * i as f32 / 6.0).collect();
    let curve = |u: f32| 0.07 * (1.0 - ((u + 0.205) / 0.41).powi(2));
    for w in panel.windows(2) {
        let at = |u: f32, v: f32| g.at(u, v + curve(u), 0.042);
        b.quad(
            black,
            [
                at(w[0], 0.45),
                at(w[1], 0.45),
                at(w[1], 2.16),
                at(w[0], 2.16),
            ],
        );
    }
    let g = g.moved(-0.17, 0.0, 0.044);
    p.logo(b, &g.moved(0.05, 2.143, 0.0), Logo::OlderRed, 0.046);
    let line = |b: &mut Builder, u: f32, v: f32, high: f32, text: &str| {
        let t = Text::new(Font::Sans, high, WHITE).align(Align::Left);
        p.label_within(b, &g.moved(u, v, 0.0), text, &t, 0.33);
    };
    line(b, 0.0, 2.045, 0.045, title);
    line(b, 0.0, 1.985, 0.045, "PAVILION");
    let white = p.painted(WHITE);
    b.bar(white, &g, 0.02, 0.03, 1.86, 1.92, 0.0, 0.001, 0);
    b.tri(
        white,
        [
            g.at(0.0, 1.885, 0.0),
            g.at(0.025, 1.85, 0.0),
            g.at(0.05, 1.885, 0.0),
        ],
    );
    symbol(b, p, &g.moved(0.1, 1.885, -0.008), 0.028, false);
    symbol(b, p, &g.moved(0.17, 1.885, -0.008), 0.028, true);
    let concourse = ["Bus", "Concourse", "Gates", "B1 - B22"];
    let tracks = ["", "Train", "Tracks", "1 - 8"];
    let lines = concourse.iter().chain(tracks.iter().filter(|_| trains));
    for (i, text) in lines.enumerate() {
        line(b, 0.07, 1.78 - 0.058 * i as f32, 0.038, text);
    }
    symbol(b, p, &g.moved(0.2, 2.3, -0.03), 0.06, false);
}

/// Glass boxes that light the hall, and the exhaust shafts beside them.
fn vents(site: &mut Site) {
    let lib = site.lib;
    let p = &lib.palette;
    let [n0, n1] = SKYLIGHT_WIDTH;
    for (s, half) in SKYLIGHTS {
        let c = RIVER * s + NORTHEAST * (n0 + n1) / 2.0;
        let plan = Plan::new(site, site.ground(c, 1581.8));
        for fine in [true, false] {
            let b = if fine { &mut site.near } else { &mut site.far };
            let white = p.painted(rgb(0xdfe2e0));
            for (k, from) in [(true, s - half), (false, s + half)] {
                let f = plan.wall(from, if k { n1 } else { n0 }, k);
                b.rect(Surface::ConcreteWall, &f, 0.0, half * 2.0, -0.3, 0.45, 0.0);
                b.rect(p.frosted, &f, 0.0, half * 2.0, 0.45, 1.1, 0.0);
                let g = Frame::wall(f.at(half * 2.0, 0.0, 0.0), f.at(half * 2.0, 0.0, n0 - n1));
                b.rect(Surface::ConcreteWall, &g, 0.0, n1 - n0, -0.3, 0.45, 0.0);
                b.rect(p.frosted, &g, 0.0, n1 - n0, 0.45, 1.1, 0.0);
                b.bar(white, &g, 0.0, n1 - n0, 1.04, 1.16, -0.06, 0.06, 0);
                b.bar(white, &f, 0.0, half * 2.0, 1.04, 1.16, -0.06, 0.06, 0);
            }
            plan.sheet(
                b,
                p.frosted.into(),
                [s - half, s + half],
                [n0, n1],
                1.1,
                true,
            );
            let bays = 9;
            for i in 1..bays {
                let n = n0 + (n1 - n0) * i as f32 / bays as f32;
                let f = plan.wall(s - half, n, true);
                b.bar(white, &f, 0.0, half * 2.0, 1.08, 1.15, -0.04, 0.04, 0);
            }
            if half > 2.0 {
                let f = plan.wall(s - 0.05, n0, true);
                b.bar(white, &f, 0.0, 0.1, 1.08, 1.16, 0.0, n1 - n0, 0);
            }
        }
    }
    for (c, half, high) in VENTS {
        let q = RIVER * c.x + NORTHEAST * c.y;
        let plan = Plan::new(site, site.ground(q, 1581.8));
        for b in [&mut site.near, &mut site.far] {
            let wall = Skin::from(Surface::ConcreteWall).shaded(1.15);
            for k in [true, false] {
                let turn = if k { 1.0 } else { -1.0 };
                let f = plan.wall(c.x - half.x * turn, c.y + half.y * turn, k);
                b.rect(wall, &f, 0.0, half.x * 2.0, -0.3, high, 0.0);
                b.rect(
                    p.painted(rgb(0x5e6163)),
                    &f,
                    0.4,
                    half.x * 2.0 - 0.4,
                    high - 1.1,
                    high - 0.3,
                    0.01,
                );
                let g = Frame::wall(
                    f.at(half.x * 2.0, 0.0, 0.0),
                    f.at(half.x * 2.0, 0.0, -half.y * 2.0),
                );
                b.rect(wall, &g, 0.0, half.y * 2.0, -0.3, high, 0.0);
            }
            plan.sheet(
                b,
                p.painted(rgb(0xdcdedb)),
                [c.x - half.x, c.x + half.x],
                [c.y - half.y, c.y + half.y],
                high,
                true,
            );
        }
    }
}

/// Paves over a bus lane where the surface stays open, because the ground lies
/// too close above the lane.
fn lids(site: &mut Site, wide: [f32; 2]) {
    let open = |s: i32| {
        (0..=8).any(|k| {
            let n = wide[0] + (wide[1] - wide[0]) * k as f32 / 8.0;
            let p = (RIVER * (s as f32 + 0.5) + NORTHEAST * n).as_dvec2();
            let hit = site.input.surface.at(p, 1581.9, 2.5);
            hit.is_none_or(|h| h.z < 1579.0)
        })
    };
    let mut runs: Vec<[i32; 2]> = Vec::new();
    for s in (ENDS[0] as i32..ENDS[1] as i32).filter(|&s| open(s)) {
        match runs.last_mut() {
            Some(r) if r[1] + 1 >= s => r[1] = s + 1,
            _ => runs.push([s - 1, s + 1]),
        }
    }
    for r in runs {
        lid(site, wide, [r[0], r[1] + 1]);
    }
}

fn lid(site: &mut Site, wide: [f32; 2], length: [i32; 2]) {
    let z = |s: i32, n: f32| site.ground(RIVER * s as f32 + NORTHEAST * n, 1581.9) - 0.015;
    let edge: Vec<[f32; 2]> = (length[0]..=length[1])
        .map(|s| [z(s, wide[0] - 1.0), z(s, wide[1] + 1.0)])
        .collect();
    let plan = Plan::new(site, 0.0);
    for b in [&mut site.near, &mut site.far] {
        for (i, k) in edge.windows(2).enumerate() {
            let s = (length[0] + i as i32) as f32;
            let q = [
                plan.at(s, wide[0], k[0][0]),
                plan.at(s, wide[1], k[0][1]),
                plan.at(s + 1.0, wide[1], k[1][1]),
                plan.at(s + 1.0, wide[0], k[1][0]),
            ];
            b.quad(Surface::Sidewalk, q);
            let [a, e, g, h] = q.map(|p| p - Vec3::Z * 0.6);
            b.quad(Surface::ConcreteWall, [e, a, h, g]);
        }
    }
}

/// The roof over the mouth of the ramp, which buses pass below.
fn ramp_roof(site: &mut Site, building: &Building) {
    const CLEAR: f32 = 4.9;
    let p = &site.lib.palette;
    let (c, axis, half) = bounding_box(&ring(&building.footprint.outer));
    let (across, half) = if half.x > half.y {
        (axis, half)
    } else {
        (axis.perp(), Vec2::new(half.y, half.x))
    };
    // The ramp climbs to the north.
    let out = across.perp() * across.perp().y.signum();
    let hit = site.input.surface.at(c.as_dvec2(), 1577.0, 2.0);
    let floor = hit.map_or(1576.0, |h| h.z as f32);
    let plaza = 1581.6;
    let top = (floor + building.height).clamp(plaza + 2.4, plaza + 4.5);
    // The plaza covers the ramp from here to the point where the tunnel starts,
    // and joins the ground on both sides.
    const STEP: f32 = 2.0;
    let ground = |p: Vec2| {
        let hit = site.input.surface.at(p.as_dvec2(), 1582.0, 1.5);
        hit.map_or(floor, |h| h.z as f32)
    };
    let mut rows: Vec<[(f32, f32); 4]> = Vec::new();
    for k in 0..12 {
        let row = |x: f32| c + across * x - out * (half.y + STEP * k as f32);
        let edge = |side: f32| {
            let reach = (0..28).map(|i| half.x + i as f32 * 0.5);
            let far = reach.clone().find(|x| ground(row(x * side)) > plaza - 0.7);
            let x = far.unwrap_or(half.x) * side;
            (x, far.map_or(plaza, |_| ground(row(x)) + 0.02))
        };
        rows.push([edge(-1.0), (-half.x, plaza), (half.x, plaza), edge(1.0)]);
        if ground(row(0.0)) > plaza - 0.7 {
            break;
        }
    }
    let origin = site.origin.as_vec3();
    for b in [&mut site.near, &mut site.far] {
        let wall = Skin::from(Surface::ConcretePanel).shaded(1.1);
        let (o, up) = (c.extend(0.0) - origin, Vec3::Z);
        let face = |n: Vec2, reach: f32| Frame::facing(o + (n * reach).extend(0.0), n.to_angle());
        let front = face(out, half.y);
        b.rect(wall, &front, -half.x, half.x, floor + CLEAR, top, 0.0);
        for side in [-1.0f32, 1.0] {
            let (a, z) = (side * (half.x - 0.5), side * half.x);
            let (u0, u1) = (a.min(z), a.max(z));
            let deep = -half.y * 2.0;
            b.bar(
                wall,
                &front,
                u0,
                u1,
                floor - 0.5,
                floor + CLEAR,
                deep,
                0.0,
                0,
            );
        }
        b.rect(
            wall,
            &face(-out, half.y),
            -half.x,
            half.x,
            plaza - 0.6,
            top,
            0.0,
        );
        for n in [across, -across] {
            b.rect(
                wall,
                &face(n, half.x),
                -half.y,
                half.y,
                floor - 0.5,
                top,
                0.0,
            );
        }
        let corner = |x: f32, y: f32, z: f32| o + (across * x + out * y).extend(0.0) + up * z;
        let sheet = |z: f32| {
            let mut q = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .map(|(x, y)| corner(x * half.x, y * half.y, z));
            if across.perp().y < 0.0 {
                q.reverse();
            }
            q
        };
        let side = |q: [Vec3; 4]| match across.perp_dot(out) > 0.0 {
            true => q,
            false => [q[1], q[0], q[3], q[2]],
        };
        for (k, w) in rows.windows(2).enumerate() {
            let y = |k: usize| -half.y - STEP * k as f32;
            for i in 0..3 {
                let [a, z] = [w[1][i], w[1][i + 1]].map(|(x, z)| corner(x, y(k + 1), z));
                let [d, e] = [w[0][i], w[0][i + 1]].map(|(x, z)| corner(x, y(k), z));
                b.quad(Surface::Sidewalk, side([a, z, e, d]));
            }
            let x = half.x - 0.5;
            let under = [(-x, k + 1), (x, k + 1), (x, k), (-x, k)];
            let q = under.map(|(x, k)| corner(x, y(k), floor + CLEAR));
            let gray = Skin::from(Surface::ConcreteWall).shaded(0.8);
            b.quad(gray, side([q[1], q[0], q[3], q[2]]));
            for x in [-x, x] {
                let at = |k: usize, z: f32| corner(x, y(k), z);
                let (lo, hi) = (floor - 0.5, floor + CLEAR);
                let q = [at(k, lo), at(k + 1, lo), at(k + 1, hi), at(k, hi)];
                b.quad(
                    gray,
                    side(if x < 0.0 { [q[1], q[0], q[3], q[2]] } else { q }),
                );
            }
        }
        let mut soffit = sheet(floor + CLEAR);
        soffit.reverse();
        b.quad(Skin::from(Surface::ConcreteWall).shaded(0.8), soffit);
        b.quad(p.painted(rgb(0xe6e6e0)), sheet(top));
    }
}

/// Cream lockers back to back, with a door on each side.
fn locker_row(site: &mut Site, building: &Building) {
    const HIGH: f32 = 1.27;
    let p = &site.lib.palette;
    let (c, axis, half) = bounding_box(&ring(&building.footprint.outer));
    let (axis, long) = if half.x > half.y {
        (axis, half.x)
    } else {
        (axis.perp(), half.y)
    };
    let z = site.ground(c, 1581.6) - site.origin.z as f32;
    let o = (c - site.origin.truncate().as_vec2()).extend(z);
    let count = (long * 2.0 / 0.97).round().max(1.0);
    let pitch = long * 2.0 / count;
    let cream = p.painted(rgb(0xdcd6c4));
    let seam = p.painted(rgb(0xb4ae9d));
    let f = Frame::facing(o, axis.perp().to_angle());
    let bar = |b: &mut Builder, a: f32, z: f32| {
        b.bar(cream, &f, a, z, 0.0, HIGH, -1.1, 1.1, 0);
    };
    bar(&mut site.far, -long, long);
    let b = &mut site.near;
    for k in 0..count as i32 {
        let u = -long + pitch * k as f32;
        bar(b, u + 0.012, u + pitch - 0.012);
        for g in [f, f.flipped()] {
            let mid = (u + pitch / 2.0) * g.r.dot(f.r);
            let (d, w) = (g.moved(mid, 0.0, 1.1), pitch * 0.4);
            for (a, z, low, high) in [
                (-w, w, 0.07, 0.085),
                (-w, w, 1.18, 1.195),
                (-w, 0.015 - w, 0.07, 1.195),
                (w - 0.015, w, 0.07, 1.195),
            ] {
                b.rect(seam, &d, a, z, low, high, 0.003);
            }
            b.bar(
                p.painted(BLACK),
                &d,
                w - 0.12,
                w - 0.08,
                0.72,
                0.88,
                0.0,
                0.04,
                0,
            );
        }
    }
    for side in [-1.0f32, 1.0] {
        let end = Frame::facing(
            o + (axis * side * long).extend(0.0),
            (axis * side).to_angle(),
        );
        b.rect(
            p.painted(rgb(0x1f9a4c)),
            &end,
            -0.14,
            0.14,
            0.62,
            0.95,
            0.004,
        );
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
