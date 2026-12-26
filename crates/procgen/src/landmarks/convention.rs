//! Colorado Convention Center: two glass halls under tilted roofs along 14th
//! Street, the north one on columns above the light rail tracks.  Plan from
//! 2022 aerial photos, walls from photos of 2008 to 2025.

use glam::{Vec2, Vec3};
use rtd_render::{GlassRain, Image, Material, Shading, Surface, kelvin, srgb};

use super::civic::sign;
use super::massing::RoofShape;
use super::stage::{Stage, circle};
use super::style::{Finish, Pattern};
use crate::kit::{Frame, Skin, inset, polygon, rgb, skip};
use crate::palette::{Font, Glass, Ink, Text};
use crate::passage::GOLD;

/// Roof corners, counterclockwise.  The first two lie along 14th Street.
const NORTH: [Vec2; 4] = [
    Vec2::new(71.1, 152.0),
    Vec2::new(30.55, 206.1),
    Vec2::new(9.0, 170.0),
    Vec2::new(49.6, 130.5),
];
const SOUTH: [Vec2; 4] = [
    Vec2::new(178.7, 72.1),
    Vec2::new(79.3, 143.5),
    Vec2::new(57.7, 121.7),
    Vec2::new(135.8, 47.2),
];
/// Underside and floor of the north hall above the ground, clear of the
/// trains' wire.
const DECK: [f32; 2] = [7.2, 8.6];
/// From the roof's edge along 14th Street in to the front of the deck.
const FRONT: f32 = 6.0;
/// Points of the surveyed outline which follow the roofs.
const ROOF_LINE: [Vec2; 5] = [
    Vec2::new(74.89, 147.11),
    Vec2::new(30.55, 206.09),
    Vec2::new(7.84, 170.22),
    Vec2::new(178.45, 72.09),
    Vec2::new(166.14, 81.65),
];
const EAVES: f32 = 1.9;
/// Canopy along the doors.
const DOORS: [f32; 2] = [4.6, 6.0];
/// Top of the exhibit halls' ground floor.  14th Street lies 3 m above the
/// datum.
const FOOT: f32 = 7.6;
const PANE: Vec2 = Vec2::new(3.0, 1.5);

/// Ground below the north hall and the canopy, where the ways run in the open.
pub fn undercroft() -> Vec<Vec2> {
    let ring = [NORTH[0], NORTH[1], NORTH[2], NORTH[3], SOUTH[2], SOUTH[1]];
    inset(&ring, -1.5)
}

/// A point on the front edge of the ceiling above the platforms, and the way
/// in from there, in the world.
pub(crate) fn front() -> Option<[Vec2; 2]> {
    let entry = super::entries()
        .iter()
        .find(|e| e.id == "convention-center")?;
    let roof = Roof::new(NORTH, 0.0, 0.0);
    Some([entry.plan().as_vec2() + roof.at(0.0, FRONT), roof.inward])
}

struct Roof {
    corners: [Vec2; 4],
    /// Along 14th Street from the first corner, and into the building.
    along: Vec2,
    inward: Vec2,
    top: f32,
    slope: f32,
}

impl Roof {
    fn new(corners: [Vec2; 4], top: f32, slope: f32) -> Self {
        let along = (corners[1] - corners[0]).normalize();
        Self {
            corners,
            along,
            inward: along.perp(),
            top,
            slope,
        }
    }

    fn at(&self, s: f32, t: f32) -> Vec2 {
        self.corners[0] + self.along * s + self.inward * t
    }

    /// Point of the rear edge, `m` meters from the third corner, or from the
    /// fourth when negative.
    fn rear(&self, m: f32) -> Vec2 {
        let [z, a] = [self.corners[2], self.corners[3]];
        let way = (a - z).normalize();
        if m < 0.0 { a + way * m } else { z + way * m }
    }

    fn height(&self, p: Vec2) -> f32 {
        self.top - (p - self.corners[0]).dot(self.inward) * self.slope
    }

    fn soffit(&self, p: Vec2) -> f32 {
        self.height(p) - EAVES
    }

    fn draw(&self, s: &mut Stage) {
        let top = self.corners.map(|p| p.extend(self.height(p)));
        let low = top.map(|p| p - Vec3::Z * EAVES);
        let deck = s.tint(Surface::MetalPanel, 0x5a6066);
        let white = s.tint(Surface::MetalPanel, 0xd5d8d8);
        let soffit = Skin::new(s.p.soffit, rgb(0xe6ebf0));
        s.b.quad(deck, top);
        s.b.quad(soffit, [low[1], low[0], low[3], low[2]]);
        for i in 0..4 {
            let k = (i + 1) % 4;
            s.b.quad(white, [low[i], low[k], top[k], top[i]]);
        }
    }
}

/// Clear glass from `foot` up to the soffit, between points with the outside
/// on the right.
fn glazing(s: &mut Stage, roof: &Roof, [a, z]: [Vec2; 2], foot: f32) {
    let f = Frame::wall(a.extend(0.0), z.extend(0.0));
    let w = a.distance(z);
    let (ta, tz) = (roof.soffit(a), roof.soffit(z));
    let top = |u: f32| ta + (tz - ta) * u / w;
    let glass = if s.far() {
        s.p.glass(Glass::Office)
    } else {
        s.m.custom("coated-glass", |_| Material {
            shading: Shading::Glass {
                opacity: 0.68,
                rain: GlassRain::None,
            },
            // The share of the light which the coating mirrors.
            metallic: 0.24,
            ..Material::plain(srgb(0xadcec3), 0.02)
        })
    };
    s.b.quad(
        glass,
        [
            f.at(0.0, foot, 0.0),
            f.at(w, foot, 0.0),
            f.at(w, tz, 0.0),
            f.at(0.0, ta, 0.0),
        ],
    );
    if s.far() {
        return;
    }
    let near = s.near();
    let dark = s.paint(0x4a5254);
    let pale = s.paint(0x7c8486);
    let rows = ((ta.max(tz) - foot) / PANE.y) as i32;
    for k in 0..=rows {
        let v = foot + k as f32 * PANE.y + 0.05;
        // The soffit cuts the upper rows short.
        let cut = |low: f32, high: f32| ((v - low) / (high - low).max(0.01)).clamp(0.0, 1.0) * w;
        let (u0, u1) = if v < ta.min(tz) {
            (0.0, w)
        } else if ta < tz {
            (cut(ta, tz), w)
        } else {
            (0.0, w - cut(tz, ta))
        };
        if near {
            s.b.bar(dark, &f, u0, u1, v - 0.05, v + 0.05, -0.08, 0.1, skip::ENDS);
        } else if u1 - u0 > 0.1 {
            s.b.rect(dark, &f, u0, u1, v - 0.05, v + 0.05, 0.04);
        }
    }
    let bays = (w / PANE.x).round().max(1.0) as i32;
    for i in 0..=bays {
        let u = w * i as f32 / bays as f32;
        let (v, half) = (top(u), 0.03);
        if near {
            s.b.bar(
                pale,
                &f,
                u - half,
                u + half,
                foot,
                v,
                -0.12,
                0.05,
                skip::CAPS,
            );
        } else {
            s.b.rect(pale, &f, u - half, u + half, foot, v, 0.04);
        }
    }
}

/// White steel crosses inside a wall.
fn braces(s: &mut Stage, roof: &Roof, [a, z]: [Vec2; 2], foot: f32) {
    if !s.near() {
        return;
    }
    let f = Frame::wall(a.extend(0.0), z.extend(0.0));
    let w = a.distance(z).min(6.0);
    let steel = s.paint(0xe4e8e6);
    let mut v = foot;
    while v + 6.0 < roof.soffit(a).min(roof.soffit(z)) {
        for (p, q) in [(v, v + 6.0), (v + 6.0, v)] {
            s.b.tube(
                steel,
                f.at(0.3, p, -0.7),
                f.at(w, q, -0.7),
                0.14,
                0.14,
                6,
                false,
            );
        }
        v += 6.0;
    }
}

/// Canopy with a row of glass doors below.
fn entrance(s: &mut Stage, [a, z]: [Vec2; 2], base: f32) {
    let f = Frame::wall(a.extend(base), z.extend(base));
    let w = a.distance(z);
    let white = s.tint(Surface::MetalPanel, 0xd0d3d3);
    s.b.bar(white, &f, 0.0, w, DOORS[0], DOORS[1], -1.0, 2.6, 0);
    let lobby = Finish {
        pattern: Pattern::Curtain,
        color: "c4c7c6".into(),
        frame: "c4c7c6".into(),
        glass: "Shop".into(),
        bay: 1.1,
        story: DOORS[0],
        window: [1.1, DOORS[0] - 0.9],
        fin: [0.08, 0.12],
        ..Finish::default()
    };
    let back = [a - f.n.truncate() * 0.4, z - f.n.truncate() * 0.4];
    let ring = [
        back[0],
        back[1],
        back[1] - f.n.truncate(),
        back[0] - f.n.truncate(),
    ];
    s.volume(&lobby, &ring, [base, base + DOORS[0]], RoofShape::Flat, 0.0);
    if !s.far() {
        let style = Text::new(Font::Sans, (w * 0.05).min(1.3), rgb(0xf2f4f3)).ink(Ink::Free);
        let at = [w / 2.0, DOORS[1] + 0.1, 2.4];
        (s.p).write(&mut s.b, &f, style, at, "COLORADO CONVENTION CENTER");
    }
    sign(
        s,
        &f,
        [w / 2.0, DOORS[0] + 0.45, 2.62],
        Font::Sans,
        0.4,
        0x8a8e8e,
        "14TH STREET",
    );
}

/// Brings a wall which ends up to 1 m short of the north hall's rear edge below
/// that roof.
fn meet_north_roof(ring: &mut [Vec2]) {
    let [z, a] = [NORTH[2], NORTH[3]];
    let way = (a - z).normalize();
    for p in ring {
        let (along, off) = (way.dot(*p - z), way.perp_dot(*p - z));
        if off.abs() < 1.0 && (-2.0..a.distance(z) + 0.1).contains(&along) {
            *p += way.perp() * (0.04 - off);
        }
    }
}

/// Exhibit halls behind the glass, in gray metal over a ground floor of glass.
fn exhibits(s: &mut Stage) {
    s.parts(|p| p.bottom() > 0.0);
    let metal = s.finish("body");
    let foot = Finish {
        pattern: Pattern::Curtain,
        color: "7f8382".into(),
        frame: "6a6e6e".into(),
        glass: "Shop".into(),
        bay: 3.0,
        story: FOOT / 2.0,
        window: [3.0, 3.3],
        ..Finish::default()
    };
    let massing = s.massing;
    let joint = s.matte(0x5c5f5e);
    for (i, part) in massing.part.iter().enumerate() {
        if part.bottom() > 0.0 {
            continue;
        }
        let mut ring = part.outline();
        if i == 0 {
            // The survey counts the roofs' overhang to the building.
            ring.retain(|p| ROOF_LINE.iter().all(|c| p.distance(*c) > 0.1));
            ring.extend([SOUTH[3], SOUTH[2], NORTH[3]]);
        }
        meet_north_roof(&mut ring);
        s.volume(&foot, &ring, [0.0, FOOT], RoofShape::Flat, 0.0);
        s.volume(&metal, &ring, [FOOT, part.top()], RoofShape::Flat, 0.0);
        if s.near() {
            let edge = inset(&ring, -0.03);
            let mut z = FOOT + 2.6;
            while z < part.top() - 1.0 {
                s.b.band(joint, &edge, z, z + 0.07);
                z += 2.6;
            }
        }
    }
}

/// Light on a wall from lamps which shine up at the wall's upper part.
fn uplit() -> Image {
    let (width, height) = (4, 64);
    let shade = |y: u32| {
        let up = 1.0 - (y as f32 + 0.5) / height as f32;
        let t = ((up - 0.15) / 0.65).clamp(0.0, 1.0);
        let light = 0.25 + 0.75 * t * t * (3.0 - 2.0 * t);
        (light.powf(1.0 / 2.2) * 255.0) as u8
    };
    let rgba = (0..height)
        .flat_map(|y| [shade(y); 4].repeat(width as usize))
        .collect();
    Image {
        width,
        height,
        rgba,
    }
}

/// What shows through the glass: a white wall, galleries, saucers of light
/// below the roof, and columns.
fn interior(
    s: &mut Stage,
    roof: &Roof,
    [a, z]: [Vec2; 2],
    floor: f32,
    galleries: &[[f32; 2]],
    length: [f32; 2],
) {
    // The far version's glass is opaque.
    if s.far() {
        return;
    }
    let white = s.m.custom("lit-hall", |up| Material {
        emissive_map: Some(up.create_image(uplit())),
        // Luminance near the lamps.
        emissive: kelvin(4000.0).map(|c| c * 130.0),
        weathered: false,
        ..Material::plain(srgb(0xf0f4f8), 0.85)
    });
    let f = Frame::wall(a.extend(0.0), z.extend(0.0));
    let w = a.distance(z);
    // Short of the image's edges, which repeat.
    let (top, bottom) = (0.02, 0.98);
    s.b.quad_uv(
        white,
        [
            f.at(0.0, floor, 0.06),
            f.at(w, floor, 0.06),
            f.at(w, roof.soffit(z), 0.06),
            f.at(0.0, roof.soffit(a), 0.06),
        ],
        [[0.0, bottom], [1.0, bottom], [1.0, top], [0.0, top]].map(Vec2::from),
    );
    let pale = s.paint(0xe6e9e8);
    for [height, depth] in galleries {
        s.b.bar(
            pale,
            &f,
            2.0,
            w - 2.0,
            floor + height,
            floor + height + 0.5,
            0.0,
            *depth,
            skip::BACK,
        );
    }
    let count = ((length[1] - length[0]) / 15.0) as i32;
    for i in 0..count {
        let along = length[0] + (i as f32 + 0.5) * 15.0;
        let p = roof.at(along, 13.0);
        s.b.tube(
            pale,
            p.extend(floor),
            (p + roof.inward * 3.0).extend(roof.soffit(p + roof.inward * 3.0)),
            0.45,
            0.45,
            if s.near() { 12 } else { 6 },
            false,
        );
        let c = roof.at(along + 7.0, 16.0);
        let under = roof.soffit(c) - 6.0;
        for (r, drop) in [(3.6, 0.0), (2.2, 0.8)] {
            let c = c.extend(under - drop);
            let sides = s.sides(r);
            s.b.tube(pale, c, c + Vec3::Z * 0.7, r, r, sides, true);
        }
        if s.near() {
            let white = kelvin(4000.0);
            s.lamp(c.extend(under - 7.0), white, 26_000.0, 36.0);
        }
    }
}

fn south(s: &mut Stage) {
    let roof = Roof::new(SOUTH, 33.0, 0.15);
    roof.draw(s);
    let base = s.ground(roof.at(60.0, 0.0));
    let (rear, front) = (9.0, 2.2);
    let plan = [
        roof.rear(-9.0),
        roof.at(15.4, rear),
        roof.at(47.4, rear),
        roof.at(47.4, front),
        roof.at(98.4, front),
        roof.at(98.4, rear),
        roof.at(117.4, rear),
        roof.rear(6.0),
    ];
    for (i, w) in plan.windows(2).enumerate() {
        let wall = [w[0], w[1]];
        let doors = i == 1 || i == 5;
        glazing(s, &roof, wall, base + if doors { DOORS[1] } else { 0.3 });
        if doors {
            entrance(s, wall, base);
        } else if i != 3 {
            braces(s, &roof, wall, base + 0.3);
        }
    }
    let rear = [plan[0], plan[7]];
    interior(
        s,
        &roof,
        rear,
        base,
        &[[5.4, 14.0], [11.4, 9.0]],
        [18.0, 116.0],
    );
}

fn north(s: &mut Stage) {
    let roof = Roof::new(NORTH, 35.0, 0.2);
    roof.draw(s);
    let track = s
        .ground(roof.at(20.0, 14.0))
        .max(s.ground(roof.at(45.0, 20.0)));
    let deck = DECK.map(|v| track + v);
    let plan = [
        roof.rear(-5.0),
        roof.at(6.0, FRONT),
        roof.at(60.0, FRONT),
        roof.rear(5.0),
    ];
    for w in plan.windows(2) {
        let wall = [w[0], w[1]];
        glazing(s, &roof, wall, deck[1]);
        braces(s, &roof, wall, deck[1]);
    }
    let edge = inset(&plan, -0.4);
    let floor = polygon(&edge);
    let white = s.tint(Surface::MetalPanel, 0xd0d3d3);
    let gold = Skin::new(Surface::MetalPanel.into(), GOLD);
    s.b.floor(gold, &floor, deck[0], false);
    s.b.floor(white, &floor, deck[1], true);
    s.b.band(white, &edge, deck[0], deck[1]);
    if !s.far() {
        let concrete = s.tint(Surface::ConcreteWall, 0xb4b3ac);
        let sides = s.sides(0.6);
        for i in 0..6 {
            for t in [9.0, 26.0] {
                let p = roof.at(10.0 + i as f32 * 8.0, t);
                let ground = s.ground(p) - 0.2;
                s.b.tube(
                    concrete,
                    p.extend(ground),
                    p.extend(deck[0]),
                    0.6,
                    0.6,
                    sides,
                    false,
                );
            }
        }
    }
    interior(
        s,
        &roof,
        [plan[0], plan[3]],
        deck[1],
        &[[5.4, 9.0]],
        [6.0, 52.0],
    );
}

/// Flat roof with a round hole over the way in between the halls.
fn canopy(s: &mut Stage) {
    let ring = [
        Vec2::new(50.0, 132.0),
        Vec2::new(60.0, 122.0),
        Vec2::new(80.0, 140.8),
        Vec2::new(70.2, 150.5),
    ];
    let (center, radius) = (Vec2::new(68.9, 141.6), 4.6);
    let mut hole = circle(center, radius, s.sides(radius), 0.0);
    // Clockwise, so that the rim faces the hole.
    hole.reverse();
    let mut plan = polygon(&ring);
    plan.holes.push(hole.iter().map(|p| p.to_array()).collect());
    let white = s.tint(Surface::MetalPanel, 0xd5d8d8);
    let base = s.ground(ring[2]);
    s.b.slab(white, &plan, base + 13.6, base + 15.2);
    let wall = [Vec2::new(60.5, 124.5), Vec2::new(52.5, 133.5)];
    let f = Frame::wall(wall[0].extend(base), wall[1].extend(base));
    let w = wall[0].distance(wall[1]);
    let shop = Finish {
        pattern: Pattern::Curtain,
        color: "d0d3d3".into(),
        frame: "4a5254".into(),
        glass: "Shop".into(),
        bay: PANE.x,
        story: 6.8,
        window: [PANE.x, 5.4],
        ..Finish::default()
    };
    let back = f.n.truncate() * 1.0;
    let lobby = [wall[0], wall[1], wall[1] - back, wall[0] - back];
    s.volume(&shop, &lobby, [base, base + 13.6], RoofShape::Flat, 0.0);
    if s.near() {
        let warm = rtd_render::kelvin(3500.0);
        s.lamp(f.at(w / 2.0, 12.6, 5.0), warm, 1200.0, 26.0);
    }
}

pub fn build(s: &mut Stage) {
    exhibits(s);
    south(s);
    north(s);
    canopy(s);
}
