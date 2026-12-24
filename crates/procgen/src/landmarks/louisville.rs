//! Louisville's recreation and senior center beside Via Appia, as it stands
//! since the expansion of 2019, and the courts, the rink, and the skate park
//! to the west.
//!
//! Plans of the building count meters along the walls, which stand
//! [`TURN`] degrees off the compass: `u` runs east, and `v` runs north.

use glam::{Vec2, Vec3};
use rtd_render::{Image, Surface};

use super::massing::parapet_roof;
use super::stage::Stage;
use crate::facades::{Curtain, Fill, Opening, Window, curtain, punched, window};
use crate::kit::{Frame, Rng, Skin, polygon, rgb, skip};
use crate::palette::{Align, Font, Glass, Lamp, Text};

const TURN: f32 = 21.5;
/// Walls reach below the ground, which falls away to the southwest.
const FOOT: f32 = -3.5;

/// Upper floor of the west wing: underside, foot of the glass, head of the
/// glass, and top.
const SOFFIT: f32 = 3.45;
const SILL: f32 = 4.75;
const HEAD: f32 = 8.55;
const TOP: f32 = 9.7;

const MULLION: u32 = 0xc9ccd0;
const DARK: u32 = 0x2a2c2f;

fn at(u: f32, v: f32) -> Vec2 {
    Vec2::from_angle(TURN.to_radians()).rotate(Vec2::new(u, v))
}

/// Wall between two corners of the building, and the length.
fn wall(a: [f32; 2], z: [f32; 2]) -> (Frame, f32) {
    let [a, z] = [a, z].map(|p| at(p[0], p[1]));
    (Frame::wall(a.extend(0.0), z.extend(0.0)), a.distance(z))
}

struct Skins {
    block: Skin,
    brick: Skin,
    light: Skin,
    zinc: Skin,
    wood: Skin,
    seam: Skin,
    roof: Skin,
    trim: Skin,
}

impl Skins {
    fn new(s: &Stage) -> Self {
        Self {
            block: s.tint(Surface::ConcreteBlock, 0xc6a27c),
            brick: s.tint(Surface::BrickRed, 0x9a5f49),
            light: s.tint(Surface::MetalPainted, 0xb9bdc4),
            zinc: s.tint(Surface::MetalPanel, 0x5b5e64),
            wood: s.tint(Surface::WoodPlanks, 0x9c6a41),
            seam: s.tint(Surface::MetalPanel, 0xbcc6c0),
            roof: s.tint(Surface::RoofMembrane, 0xe8e8e4),
            trim: s.paint(0x8f9498),
        }
    }
}

pub fn recreation_center(s: &mut Stage) {
    let k = Skins::new(s);
    volumes(s, &k);
    west_wing(s, &k);
    south_wing(s, &k);
    senior_wing(s, &k);
    grounds(s, &k);
    if !s.far() {
        plaza(s, &k);
        playground(s, &k);
    }
}

/// Flat-roofed volume.  Another function draws the walls listed in `open`.
fn volume(s: &mut Stage, skin: Skin, roof: Skin, plan: &[[f32; 2]], top: f32, open: &[usize]) {
    let n = plan.len();
    for i in (0..n).filter(|i| !open.contains(i)) {
        let (f, len) = wall(plan[i], plan[(i + 1) % n]);
        s.b.rect(skin, &f, 0.0, len, FOOT, top, 0.0);
    }
    let ring: Vec<Vec2> = plan.iter().map(|p| at(p[0], p[1])).collect();
    parapet_roof(&mut s.b, skin, roof, &ring, top);
}

fn rect([u0, u1]: [f32; 2], [v0, v1]: [f32; 2]) -> [[f32; 2]; 4] {
    [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
}

fn volumes(s: &mut Stage, k: &Skins) {
    let hall = rect([-14.0, 17.7], [-47.2, -15.0]);
    volume(s, k.block, k.roof, &hall, 9.2, &[]);
    let gym = [
        [3.0, -28.7],
        [59.7, -28.7],
        [59.7, 5.6],
        [57.0, 8.2],
        [3.0, 8.2],
    ];
    volume(s, k.brick, k.roof, &gym, 9.1, &[]);
    let core = rect([-2.5, 3.0], [-15.0, 4.0]);
    volume(s, k.brick, k.roof, &core, 8.9, &[]);
    let pool = rect([36.1, 58.8], [-60.7, -28.5]);
    volume(s, k.block, k.roof, &pool, 7.7, &[]);
    let lockers = rect([17.7, 36.2], [-53.8, -28.6]);
    volume(s, k.block, k.roof, &lockers, 4.0, &[]);

    // Clerestory over the old lobby, and the gable to the west.
    let q = |u: f32, v: f32, z: f32| at(u, v).extend(z);
    let ridge = [10.9, -2.7];
    s.b.quad(
        k.seam,
        [
            q(18.0, 1.6, 9.1),
            q(-0.5, 1.6, 9.1),
            q(1.5, ridge[1], ridge[0]),
            q(18.0, ridge[1], ridge[0]),
        ],
    );
    s.b.tri(
        k.seam,
        [
            q(-0.5, 1.6, 9.1),
            q(-0.5, ridge[1], 9.1),
            q(1.5, ridge[1], ridge[0]),
        ],
    );
    let (f, len) = wall([-0.5, ridge[1]], [18.0, ridge[1]]);
    s.b.rect(s.p.glass(Glass::Office), &f, 2.0, len, 8.9, ridge[0], 0.0);
    let gable = [f.at(0.0, 8.9, 0.0), f.at(2.0, 8.9, 0.0)];
    s.b.tri(k.trim, [gable[0], gable[1], f.at(2.0, ridge[0], 0.0)]);
    let (f, _) = wall([18.0, ridge[1]], [18.0, 1.6]);
    let east = [f.at(0.0, 8.9, 0.0), f.at(4.3, 9.1, 0.0)];
    s.b.tri(k.trim, [east[0], east[1], f.at(0.0, ridge[0], 0.0)]);
    let crest = [q(-2.5, -2.2, 7.2), q(-14.0, -2.2, 7.2)];
    for (v, turn) in [(4.3, false), (-8.5, true)] {
        let mut eave = [q(-2.5, v, 4.3), q(-14.0, v, 4.3), crest[1], crest[0]];
        if turn {
            eave = [eave[1], eave[0], eave[3], eave[2]];
        }
        s.b.quad(k.seam, eave);
    }
    let well = rect([-14.0, -2.5], [-15.0, -8.5]).map(|p| at(p[0], p[1]));
    s.b.floor(k.roof, &polygon(&well), 4.2, true);

    if s.far() {
        return;
    }
    // Machines on the roofs.
    let gray = s.paint(0xa7aaab);
    for ([u, v], [w, d], z, h) in [
        ([-21.0, -13.2], [7.4, 3.8], 8.9, 1.9),
        ([-3.0, -54.5], [4.4, 11.0], 5.0, 4.4),
        ([31.5, -2.0], [1.8, 2.0], 8.3, 1.3),
        ([47.0, -1.5], [2.6, 3.4], 8.3, 1.5),
        ([47.5, -17.0], [2.6, 3.4], 8.3, 1.5),
        ([31.0, -14.5], [1.8, 2.0], 8.3, 1.2),
        ([7.5, -8.0], [2.0, 2.2], 8.3, 1.2),
        ([1.0, 19.0], [2.0, 2.0], 4.2, 1.1),
        ([13.0, 19.0], [2.0, 2.0], 4.2, 1.1),
    ] {
        let (f, _) = wall([u - w / 2.0, v - d / 2.0], [u + w / 2.0, v - d / 2.0]);
        s.b.bar(gray, &f, 0.0, w, z, z + h, -d, 0.0, skip::BOTTOM);
    }
}

/// Ribbon of tall panes at uneven widths.
fn ribbon(s: &mut Stage, f: &Frame, [u0, u1]: [f32; 2], [v0, v1]: [f32; 2]) {
    let room = [Vec2::new(4.2, v1 - v0), Vec2::new(u0, v0)];
    s.p.panes(&mut s.b, f, Glass::Blue, [u0, u1, v0, v1], -0.1, room);
    if s.far() {
        return;
    }
    let metal = s.paint(MULLION);
    let mut rng = Rng::at(u0, v0);
    let mut u = u0;
    while u < u1 - 0.3 {
        s.b.bar(
            metal,
            f,
            u,
            u + 0.06,
            v0,
            v1,
            -0.1,
            0.03,
            skip::BACK | skip::CAPS,
        );
        u += rng.pick(&[0.62, 0.95, 1.2]);
    }
    for (a, z) in [(v0, v0 + 0.07), (v1 - 0.07, v1)] {
        s.b.rect(metal, f, u0, u1, a, z, 0.0);
    }
}

/// Band of light metal panels.
fn band(s: &mut Stage, k: &Skins, f: &Frame, [u0, u1]: [f32; 2], [v0, v1]: [f32; 2]) {
    s.b.bar(
        k.light,
        f,
        u0,
        u1,
        v0,
        v1,
        -0.3,
        0.04,
        skip::BACK | skip::TOP,
    );
    if s.near() {
        let n = ((u1 - u0) / 4.1).round().max(1.0);
        for i in 1..n as usize {
            let u = u0 + (u1 - u0) * i as f32 / n;
            s.b.rect(k.trim, f, u - 0.012, u + 0.012, v0, v1, 0.045);
        }
    }
}

/// Dark standing-seam panels with tall slots of glass.
fn zinc(
    s: &mut Stage,
    k: &Skins,
    f: &Frame,
    [u0, u1]: [f32; 2],
    [v0, v1]: [f32; 2],
    slots: &[f32],
) {
    s.b.bar(k.zinc, f, u0, u1, v0, v1, -0.4, 0.22, skip::BACK);
    let q = f.moved(0.0, 0.0, 0.23);
    for &c in slots {
        let r = [c - 0.4, c + 0.4, v0 + 1.7, v1 - 1.1];
        let w = Window::new(Glass::Blue, rgb(DARK), 1, 3);
        window(&mut s.b, s.p, &q, r, 0.0, &w, s.detail);
    }
    if !s.near() {
        return;
    }
    let seam = k.zinc.shaded(0.72);
    let n = ((u1 - u0) / 0.6).round().max(1.0);
    for i in 1..n as usize {
        let u = u0 + (u1 - u0) * i as f32 / n;
        if slots.iter().all(|c| (c - u).abs() > 0.45) {
            s.b.rect(seam, &q, u - 0.015, u + 0.015, v0, v1, 0.004);
        }
    }
}

/// Glass above the floor at `foot`, with a pair of doors at `door`.
fn storefront(
    s: &mut Stage,
    k: &Skins,
    f: &Frame,
    [u0, u1]: [f32; 2],
    [foot, top]: [f32; 2],
    door: Option<f32>,
) {
    let c = Curtain {
        glass: Glass::Office,
        spandrel: s.paint(MULLION),
        metal: rgb(MULLION),
        bay: 1.5,
        story: top - foot,
        band: 0.0,
        fin: 0.08,
        fin_width: 0.07,
    };
    curtain(&mut s.b, s.p, f, [u0, u1], [foot, top], &c, s.detail);
    s.b.rect(k.block, f, u0, u1, FOOT, foot, 0.0);
    let Some(u) = door.filter(|_| !s.far()) else {
        return;
    };
    let metal = s.paint(MULLION);
    for v in [foot + 0.12, foot + 2.36] {
        s.b.rect(metal, f, u - 1.05, u + 1.05, v - 0.08, v + 0.08, 0.09);
    }
    for x in [-0.12, 0.12] {
        let bar = [0.9, 1.35].map(|v| f.at(u + x, foot + v, 0.16));
        s.b.pipe(s.p.steel, &bar, 0.02, 5);
    }
}

/// Side of a recess: the left side runs back from `d0` to `d1`, and the right
/// side runs forward.
fn cheek(s: &mut Stage, skin: Skin, f: &Frame, u: f32, [v0, v1]: [f32; 2], [d0, d1]: [f32; 2]) {
    s.b.quad(
        skin,
        [
            f.at(u, v0, d0),
            f.at(u, v0, d1),
            f.at(u, v1, d1),
            f.at(u, v1, d0),
        ],
    );
}

/// Square pier from the ground to `top`.
fn pier(s: &mut Stage, skin: Skin, [u0, u1]: [f32; 2], [v0, v1]: [f32; 2], top: f32) {
    let (f, w) = wall([u0, v0], [u1, v0]);
    s.b.bar(skin, &f, 0.0, w, FOOT, top, v0 - v1, 0.0, skip::CAPS);
}

/// Underside of a floor, with lamps let in.
fn soffit(s: &mut Stage, k: &Skins, plan: [[f32; 2]; 4], z: f32, lamps: &[[f32; 2]]) {
    let ring = plan.map(|p| at(p[0], p[1]));
    let wood = k.wood;
    s.b.shaded(150, |b| b.floor(wood, &polygon(&ring), z, false));
    for &[u, v] in lamps {
        let p = at(u, v).extend(z);
        if s.near() {
            s.b.disc(
                s.p.lamp(Lamp::Ceiling),
                p - Vec3::Z * 0.01,
                -Vec3::Z,
                0.11,
                8,
            );
        }
        s.lamp(p - Vec3::Z * 0.3, [1.0, 0.9, 0.76], 260.0, 11.0);
    }
}

fn west_wing(s: &mut Stage, k: &Skins) {
    let plan = [
        [-38.0, -75.7],
        [-1.7, -75.7],
        [-1.7, -68.5],
        [-3.7, -68.5],
        [-3.7, -47.2],
        [-14.0, -47.2],
        [-14.0, 4.3],
        [-38.0, 4.3],
    ];
    volume(s, k.light, k.roof, &plan, TOP, &[0, 1, 6, 7]);

    // Fronts on the parking lot, from north to south.
    let (f, len) = wall([-38.0, 4.3], [-38.0, -75.7]);
    band(s, k, &f, [0.0, 50.3], [HEAD, TOP]);
    band(s, k, &f, [0.0, 20.6], [SOFFIT, SILL]);
    band(s, k, &f, [42.4, 50.3], [3.85, SILL + 0.1]);
    ribbon(s, &f, [0.0, 20.6], [SILL, HEAD]);
    ribbon(s, &f, [42.4, 50.3], [SILL + 0.1, HEAD]);
    zinc(s, k, &f, [50.3, len], [3.6, TOP], &[53.5, 61.4, 68.6]);
    mass(s, k, &f);

    // Walls below the upper floor, from the entrance to the south end.
    let inner = f.moved(0.0, 0.0, -5.5);
    storefront(s, k, &inner, [3.5, 9.4], [0.1, SOFFIT], Some(5.5));
    s.b.rect(k.block, &inner, 9.4, 12.6, FOOT, SOFFIT, 0.0);
    storefront(s, k, &inner, [12.6, 15.0], [0.1, SOFFIT], None);
    s.b.rect(k.block, &inner, 15.0, 20.6, FOOT, SOFFIT, 0.0);
    let low = f.moved(0.0, 0.0, -1.1);
    s.b.rect(k.block, &low, 42.4, 58.0, FOOT, 3.85, 0.0);
    let entry = f.moved(0.0, 0.0, -2.2);
    storefront(s, k, &entry, [58.0, 64.0], [-0.6, 3.85], Some(61.0));
    cheek(s, k.block, &f, 58.0, [FOOT, 3.85], [-1.1, -2.2]);
    cheek(s, k.block, &f, 64.0, [FOOT, 3.85], [-2.2, -1.1]);
    s.b.rect(k.block, &low, 64.0, 71.0, FOOT, 3.85, 0.0);
    storefront(s, k, &low, [71.0, 75.3], [-1.5, 3.85], None);
    soffit(
        s,
        k,
        rect([-38.0, -35.7], [-75.7, -38.0]),
        3.6,
        &[[-37.0, -45.0], [-37.0, -56.7], [-37.0, -68.0]],
    );

    // Fronts on Via Appia, from east to west.
    let (g, _) = wall([-14.0, 4.3], [-38.0, 4.3]);
    zinc(s, k, &g, [0.0, 11.3], [SOFFIT, TOP], &[7.1]);
    ribbon(s, &g, [11.3, 12.5], [SILL, HEAD]);
    band(s, k, &g, [11.3, 12.5], [HEAD, TOP]);
    band(s, k, &g, [11.3, 12.5], [SOFFIT, SILL]);
    zinc(s, k, &g, [12.5, 15.7], [SOFFIT, TOP], &[]);
    ribbon(s, &g, [15.7, 24.0], [SILL, HEAD]);
    band(s, k, &g, [15.7, 24.0], [HEAD, TOP]);
    band(s, k, &g, [15.7, 24.0], [SOFFIT, SILL]);
    let porch = g.moved(0.0, 0.0, -3.5);
    s.b.rect(k.block, &porch, 0.0, 9.0, FOOT, SOFFIT, 0.0);
    storefront(s, k, &porch, [9.0, 18.5], [0.1, SOFFIT], Some(14.6));
    pier(s, k.block, [-37.9, -36.6], [2.0, 3.3], SOFFIT);
    pier(s, k.block, [-37.9, -33.4], [-6.9, -5.5], SOFFIT);
    pier(s, k.block, [-27.0, -26.1], [3.1, 4.0], SOFFIT);
    pier(s, k.block, [-21.0, -20.1], [3.1, 4.0], SOFFIT);
    soffit(
        s,
        k,
        rect([-38.0, -32.4], [-16.4, 4.3]),
        SOFFIT,
        &[[-35.2, 0.5], [-35.2, -9.5], [-35.2, -14.0]],
    );
    soffit(
        s,
        k,
        rect([-32.5, -14.0], [0.7, 4.3]),
        SOFFIT,
        &[[-29.0, 2.5], [-24.0, 2.5]],
    );
}

/// Block wall with the center's name and three tall bays.
fn mass(s: &mut Stage, k: &Skins, f: &Frame) {
    const BAYS: [[f32; 2]; 3] = [[29.0, 31.4], [33.6, 36.1], [38.1, 40.7]];
    const ENDS: [f32; 2] = [20.6, 42.4];
    const EAVE: f32 = 8.9;
    let [porch, sill, head] = [3.85, 4.85, 7.45];
    let deep = -3.2;
    let f = &f.moved(0.0, 0.0, 0.05);
    s.b.rect(k.block, f, ENDS[0], ENDS[1], head, EAVE, 0.0);
    s.b.rect(k.block, f, ENDS[0], BAYS[0][0], FOOT, head, 0.0);
    // The corner stands out from the entrance's porch.
    cheek(s, k.block, f, ENDS[0], [FOOT, SOFFIT], [-5.5, 0.0]);
    cheek(s, k.block, f, ENDS[1], [FOOT, 3.85], [0.0, -1.1]);
    for (i, [a, z]) in BAYS.into_iter().enumerate() {
        let next = BAYS.get(i + 1).map_or(ENDS[1], |b| b[0]);
        s.b.rect(k.block, f, z, next, FOOT, head, 0.0);
        let w = Window::new(Glass::Blue, rgb(MULLION), 3, 1);
        window(&mut s.b, s.p, f, [a, z, sill, head], -0.35, &w, s.detail);
        s.b.rect(k.light, f, a, z, porch, sill, -0.3);
        cheek(s, k.block, f, a, [FOOT, head], [0.0, deep]);
        cheek(s, k.block, f, z, [FOOT, head], [deep, 0.0]);
    }
    let [first, last] = [BAYS[0][0], BAYS[2][1]];
    let back = f.moved(0.0, 0.0, deep);
    let glass = |c: f32| {
        let fill = Fill::Window(Window::new(Glass::Office, rgb(DARK), 2, 2));
        Opening::new(c, 1.7, 0.1, 2.9, fill)
    };
    let holes = [glass(30.2), glass(34.9), glass(39.4)];
    let r = [first, last, FOOT, porch];
    punched(&mut s.b, s.p, &back, k.block, r, &holes, s.detail);
    let (u, v) = (-38.0, 4.3);
    soffit(
        s,
        k,
        rect([u, u - deep], [v - last, v - first]),
        porch,
        &[[-36.6, -26.0], [-36.6, -35.0]],
    );
    let style = Text::new(Font::Sans, 0.34, rgb(0xc8cccf)).align(Align::Left);
    for (z, line) in [(2.4, "LOUISVILLE RECREATION"), (1.85, "& SENIOR CENTER")] {
        s.p.write(&mut s.b, f, style, [22.4, z, 0.03], line);
    }
    let p = f.at(25.0, SOFFIT, 1.6);
    s.lamp(p, [1.0, 0.9, 0.76], 120.0, 8.0);
}

/// Terrace side: the west wing's deep eave on posts, and the low wing in pale
/// zinc.
fn south_wing(s: &mut Stage, k: &Skins) {
    const EAVE: f32 = 9.0;
    let (f, len) = wall([-38.0, -75.7], [-1.7, -75.7]);
    band(s, k, &f, [0.0, len], [EAVE, TOP]);
    let (e, w) = wall([-1.7, -75.7], [-1.7, -68.5]);
    band(s, k, &e, [0.0, w], [EAVE, TOP]);
    let plan = rect([-38.0, -1.7], [-75.7, -71.0]);
    soffit(s, k, plan, EAVE, &[[-30.0, -73.0], [-12.0, -73.0]]);
    let back = f.moved(0.0, 0.0, -4.7);
    let pane = |c: f32, v: f32, h: f32| {
        let fill = Fill::Window(Window::new(Glass::Office, rgb(DARK), 2, 3));
        Opening::new(c, 2.4, v, h, fill)
    };
    let holes: Vec<Opening> = (0..6)
        .flat_map(|i| {
            let c = 4.0 + 5.6 * i as f32;
            [pane(c, 0.3, 2.6), pane(c, 5.0, 2.6)]
        })
        .collect();
    punched(
        &mut s.b,
        s.p,
        &back,
        k.block,
        [0.0, len, FOOT, EAVE],
        &holes,
        s.detail,
    );
    for i in 0..7 {
        let u = -37.2 + 5.8 * i as f32;
        pier(s, k.wood, [u, u + 0.45], [-75.3, -74.2], EAVE);
    }

    let pale = s.tint(Surface::MetalPanel, 0x9aa1a8);
    let plan = rect([-3.7, 25.0], [-69.0, -47.2]);
    volume(s, pale, k.roof, &plan, 5.5, &[0]);
    let (f, len) = wall([-1.7, -69.0], [25.0, -69.0]);
    let foot = 2.6;
    s.b.rect(pale, &f, 0.0, len, foot, 5.5, 0.0);
    let back = f.moved(0.0, 0.0, -2.6);
    s.b.rect(k.block, &back, 0.0, len, FOOT, foot, 0.0);
    let ring = rect([-1.7, 25.0], [-69.0, -66.4]);
    soffit(s, k, ring, foot, &[[6.0, -67.7], [18.0, -67.7]]);
    for i in 0..6 {
        let u = 1.0 + 4.6 * i as f32;
        pier(s, k.wood, [u, u + 0.5], [-68.9, -68.2], foot);
    }
    if s.near() {
        // Panels of different widths and shades.
        let mut rng = Rng::new(228);
        let mut u = 0.0;
        while u < len - 0.7 {
            let w = rng.pick(&[0.3, 0.45, 0.6]);
            let v = rng.range(foot, 4.6);
            let tone = pale.shaded(rng.range(0.78, 1.0));
            s.b.rect(tone, &f, u, u + w, v, (v + 2.0).min(5.5), 0.006);
            u += w;
        }
    }
}

/// The senior center of 1990: tan block under a skirt of standing-seam metal
/// around a flat roof.
fn senior_wing(s: &mut Stage, k: &Skins) {
    const EAVE: f32 = 3.3;
    const RIDGE: f32 = 6.15;
    const DECK: f32 = 4.25;
    // The south side stands against the taller wings.
    let outer = [
        [21.4, 3.2],
        [21.4, 30.7],
        [-9.4, 30.7],
        [-9.4, 27.8],
        [-15.8, 27.8],
        [-15.8, 3.2],
    ];
    let inset = |d: f32| {
        [
            [21.4 - d, 3.2],
            [21.4 - d, 30.7 - d],
            [-9.4 + d, 30.7 - d],
            [-9.4 + d, 27.8 - d],
            [-15.8 + d, 27.8 - d],
            [-15.8 + d, 3.2],
        ]
    };
    let (walls, ridge) = (inset(0.7), inset(4.9));
    let up = |p: [f32; 2], z: f32| at(p[0], p[1]).extend(z);
    let pane = |c: f32| {
        let fill = Fill::Window(Window::new(Glass::Office, rgb(DARK), 2, 1));
        Opening::new(c, 1.9, 1.15, 1.5, fill)
    };
    for i in 0..5 {
        let j = i + 1;
        let slope = [
            up(outer[i], EAVE),
            up(outer[j], EAVE),
            up(ridge[j], RIDGE),
            up(ridge[i], RIDGE),
        ];
        s.b.quad(k.seam, slope);
        s.b.quad(
            k.seam,
            [
                up(ridge[j], DECK),
                up(ridge[i], DECK),
                up(ridge[i], RIDGE),
                up(ridge[j], RIDGE),
            ],
        );
        let (f, len) = wall(outer[i], outer[j]);
        s.b.rect(k.light, &f, 0.0, len, EAVE - 0.28, EAVE, 0.0);
        s.b.quad(
            k.light,
            [
                up(outer[i], EAVE - 0.28),
                up(walls[i], EAVE - 0.28),
                up(walls[j], EAVE - 0.28),
                up(outer[j], EAVE - 0.28),
            ],
        );
        let (f, len) = wall(walls[i], walls[j]);
        let n = (len / 4.2) as usize;
        let mut holes: Vec<Opening> = (0..n)
            .map(|h| pane(len * (h as f32 + 0.5) / n as f32))
            .collect();
        if i == 4 {
            // Doors by the garden.
            let door = Opening::new(len * 0.62, 1.9, 0.12, 2.4, Fill::GlassDoor(rgb(DARK)));
            holes.insert(0, door);
        }
        let r = [0.0, len, FOOT, EAVE - 0.2];
        punched(&mut s.b, s.p, &f, k.block, r, &holes, s.detail);
        if s.near() {
            seams(s, k.seam.shaded(0.8), slope);
        }
    }
    let deck = ridge.map(|p| at(p[0], p[1]));
    s.b.floor(k.roof, &polygon(&deck), DECK, true);
    let (f, _) = wall(walls[4], walls[5]);
    s.lamp(f.at(14.8, 2.9, 1.0), [1.0, 0.86, 0.66], 160.0, 9.0);
    // Bricks of the older wing show below the eaves on the loading court.
    let (f, _) = wall([57.0, 8.2], [21.4, 8.2]);
    if !s.far() {
        let gate = |c: f32| Opening::new(c, 3.0, 0.0, 3.2, Fill::Dock(rgb(0x9a9c9a)));
        let r = [2.0, 34.0, -0.2, 4.0];
        let q = f.moved(0.0, 0.0, 0.02);
        punched(
            &mut s.b,
            s.p,
            &q,
            k.brick,
            r,
            &[gate(18.0), gate(23.0)],
            s.detail,
        );
        s.lamp(f.at(20.5, 4.4, 1.0), [1.0, 0.92, 0.8], 260.0, 14.0);
    }
}

/// Standing seams which climb a roof from the eave to the ridge.
fn seams(s: &mut Stage, skin: Skin, [a, b, c, d]: [Vec3; 4]) {
    let along = (b - a).normalize();
    let len = a.distance(b);
    let up = (d - a) - along * (d - a).dot(along);
    let [left, right] = [(d - a).dot(along), len - (c - a).dot(along)];
    let lift = (b - a).cross(d - a).normalize() * 0.035;
    let n = (len / 0.6) as usize;
    for i in 1..n {
        let u = i as f32 * 0.6;
        // Hips cut the seams short, and valleys draw them out.
        let reach = |edge: f32, from: f32| if edge > 0.0 { from / edge } else { 1.0 };
        let t = reach(left, u).min(reach(right, len - u)).min(1.0);
        let foot = a + along * u;
        let head = foot + up * t;
        let side = along * 0.02;
        s.b.quad(
            skin,
            [
                foot - side + lift,
                foot + side + lift,
                head + side + lift,
                head - side + lift,
            ],
        );
    }
}

/// Planting beds, curbs, and walks.
fn grounds(s: &mut Stage, k: &Skins) {
    if s.far() {
        return;
    }
    let concrete = s.tint(Surface::Sidewalk, 0xb9b4a9);
    let stones = s.tint(Surface::Gravel, 0xc4b8a6);
    let red = s.paint(0x9c2f2a);
    let traces: Vec<(String, Vec<Vec2>)> = (0..s.massing.trace.len())
        .map(|i| (s.massing.trace[i].osm.clone(), s.trace(i)))
        .collect();
    let mut rng = Rng::new(900);
    for (kind, ring) in &traces {
        match kind.as_str() {
            "plaza" => {
                s.pave(concrete, ring, 2.5, 0.13);
                curb(s, ring, 0.13, |p| {
                    // Fire lane along the drive.
                    if p.x < -39.0 && p.y > -22.0 && p.y < 9.0 {
                        red
                    } else {
                        concrete
                    }
                });
            }
            "island" => {
                s.pave(concrete, ring, 2.5, 0.17);
                curb(s, ring, 0.17, |_| concrete);
            }
            _ => {
                curb(s, ring, 0.19, |_| concrete);
                let inner = crate::kit::inset(ring, 0.18);
                s.pave(concrete, ring, 2.5, 0.18);
                s.pave(stones, &inner, 2.5, 0.21);
                planting(s, &inner, &mut rng);
            }
        }
    }
    let foot = Vec2::new(-37.2, -44.4);
    let z = s.ground(foot);
    let (f, _) = wall([0.0, 0.0], [1.0, 0.0]);
    let f = Frame {
        o: foot.extend(z),
        ..f
    };
    s.b.bar(
        k.light,
        &f,
        -0.4,
        0.4,
        0.15,
        1.35,
        -0.35,
        0.35,
        skip::BOTTOM,
    );
    monument(s, k);
}

/// Face of a curb around a ring.
fn curb(s: &mut Stage, ring: &[Vec2], h: f32, skin: impl Fn(Vec2) -> Skin) {
    for (i, &a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let n = (a.distance(b) / 2.5).ceil().max(1.0);
        for j in 0..n as usize {
            let [p, q] = [j, j + 1].map(|j| a.lerp(b, j as f32 / n));
            let [zp, zq] = [p, q].map(|p| s.ground(p));
            s.b.quad(
                skin(p.midpoint(q)),
                [
                    p.extend(zp - 0.3),
                    q.extend(zq - 0.3),
                    q.extend(zq + h),
                    p.extend(zp + h),
                ],
            );
        }
    }
}

/// Boulders, shrubs, and clumps of grass among the river rock.
fn planting(s: &mut Stage, ring: &[Vec2], rng: &mut Rng) {
    if !s.near() {
        return;
    }
    let rock = s.tint(Surface::Stone, 0xb79c78);
    // Lawns turn brown and lose the tint in winter.
    let greens = [0x5d7440, 0x71833f, 0x4a6238, 0x8a8455].map(|c| s.tint(Surface::Gravel, c));
    let lo = ring.iter().copied().reduce(Vec2::min).unwrap();
    let hi = ring.iter().copied().reduce(Vec2::max).unwrap();
    let n = (crate::kit::area(ring).abs() / 1.8).clamp(6.0, 48.0) as usize;
    for _ in 0..n {
        let p = Vec2::new(rng.range(lo.x, hi.x), rng.range(lo.y, hi.y));
        let (size, kind) = (rng.range(0.2, 0.45), rng.unit());
        let skin = rng.pick(&greens);
        if !crate::kit::contains(ring, p) || crate::kit::edge_distance(ring, p) < 0.5 {
            continue;
        }
        let foot = p.extend(s.ground(p) + 0.18);
        if kind < 0.15 {
            let f = Frame::facing(foot, kind * 25.0);
            let (w, d) = (size * 1.3, size * 0.9);
            s.b.bar(rock, &f, -w, w, -0.1, size * 0.8, -d, d, skip::BOTTOM);
        } else {
            let profile = [
                (size * 0.55, 0.0),
                (size, size * 0.6),
                (size * 0.7, size * 1.25),
                (0.0, size * 1.5),
            ];
            s.b.lathe(skin, foot, &profile, 7);
        }
    }
}

/// Stone sign beside the drive, readable from both directions of Via Appia.
fn monument(s: &mut Stage, k: &Skins) {
    let o = Vec2::new(-65.5, 13.0);
    let z = s.ground(o);
    let stone = s.tint(Surface::Stone, 0xb49a7c);
    // Via Appia runs along the building here.
    let f = Frame::facing(o.extend(z), (TURN + 180.0).to_radians());
    s.b.bar(stone, &f, -1.9, 1.9, -0.6, 0.55, -0.45, 0.45, 0);
    s.b.bar(k.block, &f, -1.7, 1.7, 0.55, 1.75, -0.3, 0.3, 0);
    s.b.bar(stone, &f, -1.8, 1.8, 1.75, 1.87, -0.4, 0.4, 0);
    let style = Text::new(Font::Sans, 0.2, rgb(DARK));
    for q in [f, f.flipped()] {
        for (v, line) in [
            (1.38, "LOUISVILLE"),
            (1.06, "RECREATION &"),
            (0.74, "SENIOR CENTER"),
        ] {
            s.p.write(&mut s.b, &q, style, [0.0, v, 0.31], line);
        }
    }
}

/// Mesh between posts along the ground.
fn fence(s: &mut Stage, line: &[Vec2], h: f32, foot: f32, color: u32) {
    let mesh = Skin::new(s.p.chain_link, rgb(color));
    let post = s.paint(color);
    let step = if s.near() { 3.0 } else { 9.0 };
    for w in line.windows(2) {
        let n = (w[0].distance(w[1]) / step).ceil().max(1.0);
        for i in 0..n as usize {
            let [a, b] = [i, i + 1].map(|i| {
                let p = w[0].lerp(w[1], i as f32 / n);
                p.extend(s.ground(p) + foot)
            });
            let up = Vec3::Z * h;
            // The mesh repeats every 0.4 m.
            let (u, v) = (a.distance(b) / 0.4, h / 0.4);
            let uv = [[0.0, 0.0], [u, 0.0], [u, v], [0.0, v]].map(Vec2::from);
            s.b.quad_uv(mesh, [a, b, b + up, a + up], uv);
            s.b.tube(post, a - Vec3::Z * 0.3, a + up, 0.035, 0.035, 5, false);
            if s.near() {
                s.b.tube(post, a + up, b + up, 0.025, 0.025, 4, false);
            }
        }
    }
}

/// Patio, bicycle racks, planters, and the yard at the north side.
fn plaza(s: &mut Stage, k: &Skins) {
    let concrete = s.tint(Surface::ConcreteWall, 0xb4b0a6);
    // The patio beside the bays, behind a galvanized fence on a curb.
    let (u, v) = (-40.4, 4.3);
    let line = [
        at(-38.0, v - 26.4),
        at(u, v - 26.4),
        at(u, v - 56.0),
        at(-38.0, v - 56.0),
    ];
    for w in line.windows(2) {
        let f = Frame::wall(w[0].extend(0.0), w[1].extend(0.0));
        let len = w[0].distance(w[1]);
        let [a, z] = [w[0], w[1]].map(|p| s.ground(p));
        let top = a.max(z) + 0.35;
        s.b.bar(concrete, &f, 0.0, len, FOOT, top, -0.12, 0.12, skip::BOTTOM);
    }
    fence(s, &line, 1.1, 0.35, 0xa4aaac);
    let porch = [at(-37.8, -6.9), at(-37.8, -16.2)];
    fence(s, &porch, 1.2, 0.1, 0xa4aaac);

    // Low walls around the garden by the senior center.
    let bed = [
        [-21.5, 16.0],
        [-18.5, 13.5],
        [-17.0, 14.0],
        [-17.0, 21.0],
        [-19.5, 21.0],
    ];
    let ring = bed.map(|p| at(p[0], p[1]));
    let g = ring
        .map(|p| s.ground(p))
        .into_iter()
        .fold(f32::MIN, f32::max);
    s.b.band(concrete, &ring, g - 1.0, g + 0.5);
    let mulch = s.tint(Surface::Mulch, 0x6a4c38);
    s.b.floor(concrete, &polygon(&ring), g + 0.5, true);
    let inner = crate::kit::inset(&ring, 0.25);
    s.b.floor(mulch, &polygon(&inner), g + 0.51, true);

    // Walls which hide the trash bins from the street.
    let yard = [[38.3, 26.0], [38.3, 28.8], [48.0, 28.8], [48.0, 26.0]];
    let g = yard
        .map(|p| s.ground(at(p[0], p[1])))
        .into_iter()
        .fold(f32::MIN, f32::max);
    for w in yard.windows(2) {
        let (f, len) = wall(w[1], w[0]);
        s.b.bar(k.block, &f, 0.0, len, g - 2.0, g + 1.9, -0.2, 0.0, 0);
    }
    for (i, c) in [0x2f7a46, 0x4a4d50, 0x4a4d50, 0x3e78b4]
        .into_iter()
        .enumerate()
    {
        let u = 38.9 + 2.3 * i as f32;
        let (f, w) = wall([u, 26.4], [u + 1.9, 26.4]);
        s.b.bar(s.paint(c), &f, 0.0, w, g, g + 1.35, -1.5, 0.0, 0);
    }
    if !s.near() {
        return;
    }
    let black = s.paint(0x1c1d1f);
    let (f, _) = wall([-38.0, 4.3], [-38.0, -75.7]);
    for i in 0..13 {
        let c = f.at(12.8 + i as f32 * 0.95, 0.0, 3.6);
        let z = s.ground(c.truncate()) + 0.1;
        let hoop: Vec<Vec3> = [
            (-0.3, 0.0),
            (-0.3, 0.6),
            (-0.2, 0.8),
            (0.0, 0.88),
            (0.2, 0.8),
            (0.3, 0.6),
            (0.3, 0.0),
        ]
        .map(|(d, h)| c.with_z(z + h) + f.n * d)
        .into();
        s.b.pipe(black, &hoop, 0.035, 5);
    }
    for u in [2.4, 18.2, 27.6] {
        let c = f.at(u, 0.0, 1.5);
        let c = c.with_z(s.ground(c.truncate()) + 0.1);
        s.b.lathe(black, c, &[(0.36, 0.0), (0.5, 0.8), (0.42, 0.8)], 10);
        let leaves = s.tint(Surface::Gravel, 0x5d7440);
        s.b.lathe(leaves, c, &[(0.42, 0.75), (0.5, 1.1), (0.0, 1.4)], 8);
    }
    // Picnic tables on the patio.
    let blue = s.paint(0x2f5c86);
    for u in [31.5, 37.0] {
        let c = f.moved(u, 0.0, 1.1);
        let z = s.ground(c.o.truncate()) + 0.1;
        for (d, v, w) in [(0.0, 0.74, 0.38), (-0.7, 0.44, 0.14), (0.7, 0.44, 0.14)] {
            s.b.bar(blue, &c, -0.9, 0.9, z + v - 0.05, z + v, d - w, d + w, 0);
        }
        for x in [-0.6, 0.6] {
            s.b.bar(blue, &c, x - 0.04, x + 0.04, z, z + 0.7, -0.6, 0.6, 0);
        }
    }
}

/// Playground, picnic shelter, and terrace on the south side.
fn playground(s: &mut Stage, k: &Skins) {
    let concrete = s.tint(Surface::Sidewalk, 0xb9b4a9);
    let rubber = s.tint(Surface::Rubber, 0x63b092);
    let xy = |p: &[(f32, f32)]| -> Vec<Vec2> { p.iter().map(|&p| p.into()).collect() };
    let terrace = [
        at(-38.0, -75.7),
        at(-38.0, -84.8),
        at(-6.0, -84.8),
        at(-6.0, -75.7),
    ];
    s.pave(concrete, &terrace, 5.0, 0.08);
    let play = xy(&[
        (3.5, -93.0),
        (3.5, -98.0),
        (12.0, -97.0),
        (18.0, -93.0),
        (29.0, -91.0),
        (32.0, -86.0),
        (30.0, -80.5),
        (12.0, -87.0),
    ]);
    s.pave(rubber, &play, 5.0, 0.07);
    let edge = xy(&[(0.0, -90.0), (30.5, -78.5)]);
    fence(s, &edge, 1.1, 0.1, 0xa4aaac);
    let walk = xy(&[(1.5, -102.5), (14.0, -98.0), (34.0, -90.0)]);
    fence(s, &walk, 1.2, 0.0, 0x26282a);

    // Shelter with a white roof on four posts.
    let c = at(5.1, -88.7);
    let z = s.ground(c);
    let corner = |r: f32, i: usize| {
        let (x, y) = [(-r, -r), (r, -r), (r, r), (-r, r)][i % 4];
        c + at(x, y)
    };
    let white = s.tint(Surface::MetalPanel, 0xdfe1de);
    for i in 0..4 {
        let [a, b] = [corner(3.7, i), corner(3.7, i + 1)].map(|p| p.extend(z + 2.7));
        s.b.tri(white, [a, b, c.extend(z + 4.6)]);
        s.b.tri(k.wood, [b, a, c.extend(z + 4.5)]);
        let p = corner(2.8, i).extend(z - 0.5);
        s.b.tube(k.wood, p, p.with_z(z + 2.9), 0.16, 0.16, 8, false);
    }
    s.lamp(c.extend(z + 2.6), [1.0, 0.88, 0.7], 120.0, 9.0);

    let yellow = s.paint(0xf2c230);
    let cream = s.paint(0xe9d487);
    for (x, y) in [(0.0, -82.0), (6.0, -79.0), (23.0, -80.0)] {
        let p = Vec2::new(x, y);
        let foot = p.extend(s.ground(p));
        s.b.tube(k.trim, foot, foot + Vec3::Z * 2.5, 0.03, 0.03, 5, false);
        let top = foot + Vec3::Z * 2.05;
        s.b.lathe(cream, top, &[(1.35, 0.0), (0.0, 0.55)], 8);
        s.b.lathe(cream.shaded(0.7), top, &[(0.0, 0.5), (1.35, 0.0)], 8);
    }

    // Two towers with a bridge, a slide, and a ladder.
    let navy = s.paint(0x1f2a4c);
    let teal = s.paint(0x1fb3b8);
    let c = Vec2::new(23.5, -87.0);
    let f = Frame::facing(c.extend(s.ground(c)), (TURN - 90.0).to_radians());
    for x in [-2.6, 2.6] {
        let q = f.moved(x, 0.0, 0.0);
        for (u, d) in [(-0.7, -0.7), (0.7, -0.7), (0.7, 0.7), (-0.7, 0.7)] {
            s.b.tube(
                navy,
                q.at(u, -0.2, d),
                q.at(u, 3.1, d),
                0.07,
                0.07,
                6,
                false,
            );
        }
        s.b.bar(navy, &q, -0.75, 0.75, 1.35, 1.45, -0.75, 0.75, 0);
        for side in [-1.0f32, 1.0] {
            let slope = [
                q.at(0.95 * side, 3.0, 0.95 * side),
                q.at(0.95 * side, 3.0, -0.95 * side),
                q.at(0.0, 3.6, -0.95 * side),
                q.at(0.0, 3.6, 0.95 * side),
            ];
            s.b.quad(yellow, slope);
            s.b.quad(yellow, [slope[1], slope[0], slope[3], slope[2]]);
        }
        s.b.bar(yellow, &q, -0.7, 0.7, 1.5, 2.3, -0.72, -0.68, 0);
    }
    s.b.bar(navy, &f, -1.9, 1.9, 1.35, 1.42, -0.45, 0.45, 0);
    for d in [-0.45, 0.45] {
        s.b.bar(yellow, &f, -1.9, 1.9, 1.45, 2.2, d - 0.02, d + 0.02, 0);
    }
    let slide = [(3.3, 1.45), (4.2, 1.1), (5.4, 0.45), (6.2, 0.35)];
    for w in slide.windows(2) {
        let [(u0, v0), (u1, v1)] = [w[0], w[1]];
        for (d0, d1, h) in [(-0.3, 0.3, 0.0), (-0.34, -0.28, 0.25), (0.28, 0.34, 0.25)] {
            let (a, z) = (f.at(u0, v0 + h, d1), f.at(u1, v1 + h, d1));
            let back = f.n * (d0 - d1);
            s.b.quad(teal, [a, z, z + back, a + back]);
            if h > 0.0 {
                let down = Vec3::Z * -0.3;
                s.b.quad(teal, [a + down, z + down, z, a]);
                let [a, z] = [a + back, z + back];
                s.b.quad(teal, [z + down, a + down, a, z]);
            }
        }
    }
}

/// Offset of the courts' plans from the position in the entry.
const YARD: Vec2 = Vec2::new(200.0, 85.0);

/// Tennis courts, the rink, and the skate park, in meters east and north of
/// the recreation center.
pub fn courts(s: &mut Stage) {
    tennis(s);
    rink(s);
    skate_park(s);
}

/// Highest ground below a ring.
fn crown(s: &Stage, ring: &[Vec2]) -> f32 {
    let c = crate::kit::centroid(ring);
    ring.iter()
        .flat_map(|p| [1.0, 0.66, 0.33].map(|t| c.lerp(*p, t)))
        .map(|p| s.ground(p))
        .fold(s.ground(c), f32::max)
}

const COURT: [f32; 2] = [11.4, 24.2];

/// Blue court with white lines for tennis and pale ones for pickleball.
fn lines() -> Image {
    const W: usize = 384;
    const H: usize = 816;
    let [w, h] = COURT;
    let mut rgba = Vec::with_capacity(W * H * 4);
    let scale = [w / W as f32, h / H as f32];
    for y in 0..H {
        for x in 0..W {
            // From the middle; both halves match.
            let px = ((x as f32 + 0.5) * scale[0] - w / 2.0).abs();
            let py = ((y as f32 + 0.5) * scale[1] - h / 2.0).abs();
            let on = |v: f32, at: f32, half: f32| (v - at).abs() < half;
            let t = 0.03;
            let outer = py < 11.92 && (on(px, 5.46, t) || on(px, 4.09, t));
            let base = px < 5.49 && on(py, 11.86, 0.04);
            let service = px < 4.12 && on(py, 6.4, t) || px < t && py < 6.4;
            let small = 6.7;
            let pickle = py < small + t && on(px, 3.05, t)
                || px < 3.08 && (on(py, small, t) || on(py, 2.13, t))
                || px < t && py > 2.13 && py < small;
            let c: [u8; 3] = if outer || base || service {
                [232, 234, 236]
            } else if pickle {
                [122, 170, 214]
            } else {
                [58, 88, 142]
            };
            rgba.extend([c[0], c[1], c[2], 255]);
        }
    }
    Image {
        width: W as u32,
        height: H as u32,
        rgba,
    }
}

fn tennis(s: &mut Stage) {
    let green = s.matte(0x64885f);
    let north = [
        (-160.0, -48.0),
        (-145.5, -83.0),
        (-108.5, -71.0),
        (-120.0, -40.0),
        (-129.0, -36.0),
    ];
    let south = [
        (-145.5, -83.0),
        (-132.0, -113.0),
        (-124.0, -115.0),
        (-98.0, -100.0),
        (-108.5, -71.0),
    ];
    let face = s.m.picture("louisville-court", lines);
    let steel = s.paint(0x2b2d2f);
    let mesh = Skin::new(s.p.chain_link, rgb(0x34383a));
    let blue = Skin::new(s.m.sheet, rgb(0x2f66b8));
    let axis = -68.5f32;
    for (plan, centers, shade) in [
        (north, [(-144.7, -63.2), (-128.4, -55.7)], (-135.0, -61.5)),
        (south, [(-129.5, -96.7), (-113.2, -89.0)], (-120.9, -91.7)),
    ] {
        let ring = plan.map(|p| Vec2::from(p) + YARD);
        let z = crown(s, &ring) + 0.04;
        s.b.floor(green, &polygon(&ring), z, true);
        s.b.band(green, &ring, z - 2.0, z);
        for c in centers {
            let c = Vec2::from(c) + YARD;
            let f = Frame::ground(c.extend(z), (axis + 90.0).to_radians());
            let [w, h] = COURT.map(|v| v / 2.0);
            let whole = [0.0, 0.0, 1.0, 1.0];
            s.b.picture(face, &f, [-w, w, -h, h], 0.015, whole);
            if s.far() {
                continue;
            }
            let net = Frame::facing(c.extend(z), axis.to_radians());
            let uv = [Vec2::ZERO, Vec2::new(32.0, 2.3)];
            s.b.rect_uv(mesh, &net, [-6.4, 6.4, 0.05, 0.96], 0.0, uv);
            s.b.bar(
                s.paint(0xe6e6e2),
                &net,
                -6.4,
                6.4,
                0.92,
                1.0,
                -0.02,
                0.02,
                0,
            );
            for u in [-6.4, 6.4] {
                s.b.tube(
                    steel,
                    net.at(u, 0.0, 0.0),
                    net.at(u, 1.07, 0.0),
                    0.05,
                    0.05,
                    6,
                    true,
                );
            }
        }
        if s.far() {
            continue;
        }
        let c = Vec2::from(shade) + YARD;
        let f = Frame::facing(c.extend(z), axis.to_radians());
        let top = [(-1.2, 2.5), (1.2, 2.5), (1.2, 2.9), (-1.2, 2.9)];
        let quad = [0, 1, 2, 3].map(|i| {
            let d = if i < 2 { 1.2 } else { -1.2 };
            f.at(top[i].0, top[i].1, d)
        });
        s.b.quad(blue, quad);
        for u in [-1.1, 1.1] {
            s.b.tube(
                steel,
                f.at(u, 0.0, 0.0),
                f.at(u, 2.7, 0.0),
                0.05,
                0.05,
                6,
                false,
            );
        }
        s.b.bar(steel, &f, -1.0, 1.0, 0.42, 0.48, -0.2, 0.2, 0);
    }
    if s.far() {
        return;
    }
    let edge =
        |p: &[(f32, f32)]| -> Vec<Vec2> { p.iter().map(|&p| Vec2::from(p) + YARD).collect() };
    let around = [
        north[4], north[0], north[1], south[1], south[2], south[3], south[4], north[3], north[4],
    ];
    fence(s, &edge(&around), 3.0, 0.0, 0x34383a);
    fence(s, &edge(&[north[1], north[2]]), 3.0, 0.0, 0x34383a);
}

fn rink(s: &mut Stage) {
    let ring = s.trace(0);
    let z = crown(s, &ring) + 0.04;
    let floor = s.tint(Surface::ConcreteRoad, 0xbab6ab);
    s.b.floor(floor, &polygon(&ring), z, true);
    s.b.band(floor, &ring, z - 2.0, z);
    let boards = s.paint(0xdcdddb);
    let kick = s.paint(0xd9b53a);
    let cap = s.paint(0x3a5f8c);
    let mesh = Skin::new(s.p.chain_link, rgb(0x8d9294));
    let steel = s.paint(0x9a9ea0);
    for (i, &a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let len = a.distance(b);
        let f = Frame::wall(a.extend(z), b.extend(z));
        s.b.bar(boards, &f, 0.0, len, -0.3, 1.1, -0.12, 0.0, skip::CAPS);
        s.b.bar(cap, &f, 0.0, len, 1.1, 1.15, -0.14, 0.02, 0);
        if s.far() {
            continue;
        }
        // The kick strip shows only from inside.
        let inner = f.moved(len, 0.0, -0.12).flipped();
        s.b.rect(kick, &inner, 0.0, len, 0.0, 0.2, 0.01);
        let n = (len / 2.6).ceil();
        let uv = [Vec2::ZERO, Vec2::new(len / 0.4, 3.2)];
        s.b.rect_uv(mesh, &f, [0.0, len, 1.15, 2.45], -0.06, uv);
        s.b.bar(steel, &f, 0.0, len, 2.43, 2.48, -0.08, -0.04, skip::ENDS);
        for j in 0..n as usize {
            let u = len * j as f32 / n;
            let [p, q] = [1.1, 2.45].map(|v| f.at(u, v, -0.06));
            s.b.tube(steel, p, q, 0.03, 0.03, 5, false);
        }
    }
    if s.far() {
        return;
    }
    // Aluminum bleachers on the uphill side.
    let c = Vec2::new(-199.0, -91.0) + YARD;
    let f = Frame::facing(c.extend(s.ground(c)), (15.3f32 - 90.0).to_radians());
    for i in 0..5 {
        let (d, v) = (1.4 - 0.65 * i as f32, 0.35 + 0.22 * i as f32);
        s.b.bar(steel, &f, -4.2, 4.2, v - 0.05, v, d - 0.14, d + 0.14, 0);
        for u in [-3.6, 0.0, 3.6] {
            s.b.bar(
                steel,
                &f,
                u - 0.03,
                u + 0.03,
                -0.3,
                v,
                d - 0.03,
                d + 0.03,
                skip::CAPS,
            );
        }
    }
}

fn skate_park(s: &mut Stage) {
    let concrete = s.tint(Surface::Sidewalk, 0xb3aea2);
    let deck = s.trace(1);
    const LIFT: f32 = 0.12;
    s.pave(concrete, &deck, 5.0, LIFT);
    if s.far() {
        return;
    }
    curb(s, &deck, LIFT, |_| concrete);
    let coping = s.paint(0x6d7174);
    // Terrain has no holes here, so shade stands in for the depth of the bowls.
    for i in [2, 3] {
        let ring = s.trace(i);
        for (inset, tone) in [(0.0, 0.78), (0.9, 0.64)] {
            let ring = crate::kit::inset(&ring, inset);
            s.pave(
                concrete.shaded(tone),
                &ring,
                5.0,
                LIFT + 0.01 + inset * 0.004,
            );
        }
        let mut lip: Vec<Vec3> = ring
            .iter()
            .map(|&p| p.extend(s.ground(p) + LIFT + 0.03))
            .collect();
        lip.push(lip[0]);
        s.b.pipe(coping, &lip, 0.04, 5);
    }
    // Ledges and rails of the street section.
    let place = |x: f32, y: f32| Vec2::new(x, y) + YARD;
    for (x, y, heading, len, w, h) in [
        (-261.0, -111.9, 20.0f32, 3.4, 0.5, 0.45),
        (-260.6, -121.0, 65.0, 3.2, 0.5, 0.5),
        (-271.5, -118.0, -25.0, 5.0, 1.6, 0.6),
        (-265.5, -127.0, 30.0, 8.0, 0.9, 0.9),
    ] {
        let c = place(x, y);
        let z = s.ground(c) + LIFT;
        let f = Frame::facing(c.extend(z), (heading - 90.0).to_radians());
        let u = len / 2.0;
        s.b.bar(
            concrete,
            &f,
            -u,
            u,
            -0.4,
            h,
            -w / 2.0,
            w / 2.0,
            skip::BOTTOM,
        );
        s.b.bar(
            coping,
            &f,
            -u,
            u,
            h - 0.04,
            h + 0.01,
            w / 2.0,
            w / 2.0 + 0.04,
            0,
        );
    }
    for (a, z) in [
        ((-281.0, -112.1), (-280.1, -111.7)),
        ((-264.7, -127.9), (-260.9, -125.6)),
    ] {
        let [a, z] = [a, z].map(|p| {
            let p = place(p.0, p.1);
            p.extend(s.ground(p) + LIFT)
        });
        let up = Vec3::Z * 0.45;
        s.b.pipe(coping, &[a, a + up, z + up, z], 0.03, 5);
    }
    // Red sail beside the bowls.
    let sail = Skin::new(s.m.sheet, rgb(0xc4473f));
    let tips = [
        (-287.2, -108.8, 3.0),
        (-280.9, -109.2, 3.6),
        (-284.7, -106.3, 3.0),
    ]
    .map(|(x, y, h)| {
        let p = place(x, y);
        (p, s.ground(p), h)
    });
    s.b.tri(sail, tips.map(|(p, z, h)| p.extend(z + h)));
    for (p, z, h) in tips {
        let foot = p.extend(z - 0.3);
        s.b.tube(coping, foot, p.extend(z + h + 0.1), 0.07, 0.06, 7, true);
    }
}
