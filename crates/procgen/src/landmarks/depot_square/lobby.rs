//! Entrance to the bus station from the plaza: a red portal around a glass
//! front, and the hall over the escalators.

use glam::Vec3;
use rtd_core::world::Polygon;
use rtd_render::{Material, MaterialId, Surface, kelvin};

use super::super::stage::Stage;
use super::plaza::tangle;
use super::{ring, wall};
use crate::clocks::Style;
use crate::kit::{Frame, Rng, Skin, WHITE, polygon, rgb, skip};
use crate::palette::{Font, Lamp, Logo, Text};
use crate::stations::junction::{LOBBY, well};
use crate::stations::red_digits;

const RED: u32 = 0xb8242b;
/// Ceiling, and the underside and the top of the red roof.
const CEILING: f32 = 5.5;
const ROOF: [f32; 2] = [5.6, 6.35];

pub(crate) const HALL: [[f32; 2]; 4] = [[11.6, -26.9], [33.6, -26.9], [33.6, -11.3], [11.6, -11.3]];
const CANOPY: [[f32; 2]; 4] = [[9.3, -24.4], [28.0, -24.4], [28.0, -9.4], [9.3, -9.4]];
/// South end of the glass, where the portal's leg stands.
const LEG: f32 = -22.3;

/// RTD's letters in red neon.
fn neon(s: &Stage) -> MaterialId {
    s.m.custom("depot-square-neon", |up| {
        let art = up.create_image(Logo::OlderRed.image(256));
        Material {
            emissive_map: Some(art),
            emissive: [110.0, 100.0, 100.0],
            alpha_test: true,
            double_sided: true,
            weathered: false,
            ..Material::image(art)
        }
    })
}

pub fn draw(s: &mut Stage) {
    let red = s.tint(Surface::MetalPanel, RED);
    s.b.slab(red, &polygon(&ring(&CANOPY)), ROOF[0], ROOF[1]);
    let (f, _) = wall([9.3, LEG], [9.3, -24.4]);
    s.b.bar(red, &f, 0.0, 2.1, -0.6, ROOF[0], -2.6, 0.0, skip::CAPS);
    let brick = s.tint(Surface::BrickRed, 0xa86b50);
    let (f, _) = wall([11.6, -24.4], [11.6, -27.6]);
    s.b.rect(brick, &f, 0.0, 3.2, -0.6, 5.7, 0.0);

    front(s);
    if s.far() {
        return;
    }
    inside(s);
    let warm = s.p.lamp(Lamp::Warm);
    for (x, y) in [
        (10.4, -12.0),
        (10.4, -15.5),
        (10.4, -19.0),
        (13.0, -10.3),
        (17.0, -10.3),
        (21.0, -10.3),
    ] {
        let at = Vec3::new(x, y, ROOF[0] - 0.01);
        s.b.disc(warm, at, Vec3::NEG_Z, 0.09, 10);
    }
    let glow = kelvin(3300.0);
    s.lamp(Vec3::new(10.0, -14.0, 5.0), glow, 160.0, 11.0);
    s.lamp(Vec3::new(10.0, -20.0, 5.0), glow, 160.0, 11.0);
    s.lamp(Vec3::new(17.0, -14.0, 4.6), kelvin(4000.0), 420.0, 14.0);
    s.lamp(Vec3::new(17.5, -23.0, 4.6), kelvin(4000.0), 420.0, 14.0);
}

/// Panes from the floor to the roof on two sides, and the sliding doors.
fn front(s: &mut Stage) {
    const PANE: f32 = 11.0 / 7.0;
    const RAILS: [f32; 3] = [LOBBY + 2.65, LOBBY + 4.0, ROOF[0] - 0.05];
    let metal = s.paint(0xc6cacb);
    let (west, wide) = wall([11.6, -11.3], [11.6, LEG]);
    let (north, long) = wall([22.0, -11.3], [11.6, -11.3]);
    for (f, len) in [(west, wide), (north, long)] {
        let clear = s.p.clear;
        s.b.rect(clear, &f, 0.0, len, LOBBY, ROOF[0], 0.0);
        s.b.bar(
            metal,
            &f,
            0.0,
            len,
            -0.5,
            LOBBY + 0.08,
            -0.1,
            0.05,
            skip::BACK,
        );
        if s.far() {
            continue;
        }
        let n = (len / PANE).round();
        for i in 0..=n as u32 {
            let u = (len * i as f32 / n).clamp(0.04, len - 0.04);
            s.b.bar(
                metal,
                &f,
                u - 0.035,
                u + 0.035,
                LOBBY,
                ROOF[0],
                -0.12,
                0.04,
                skip::CAPS,
            );
        }
        for v in RAILS {
            s.b.bar(
                metal,
                &f,
                0.0,
                len,
                v - 0.035,
                v + 0.035,
                -0.1,
                0.03,
                skip::ENDS,
            );
        }
    }
    if s.far() {
        return;
    }
    let (u0, u1) = (2.0 * PANE, 5.0 * PANE);
    let head = LOBBY + 2.25;
    s.b.bar(metal, &west, u0, u1, head, LOBBY + 2.65, -0.12, 0.1, 0);
    let leaves = 6;
    for i in 0..leaves {
        let w = (u1 - u0) / leaves as f32;
        let (a, z) = (u0 + w * i as f32, u0 + w * (i + 1) as f32);
        let d = if i % 2 == 0 { 0.02 } else { 0.05 };
        for (a, z, v0, v1) in [
            (a, a + 0.06, LOBBY, head),
            (z - 0.06, z, LOBBY, head),
            (a, z, LOBBY + 0.02, LOBBY + 0.2),
            (a, z, LOBBY + 0.98, LOBBY + 1.08),
        ] {
            s.b.bar(metal, &west, a, z, v0, v1, d, d + 0.04, skip::BACK);
        }
    }
    let middle = west.moved((u0 + u1) / 2.0, 0.0, 0.0);
    let half = 0.62;
    let high = half / Logo::OlderRed.aspect();
    let face = [-half, half, 4.95 - high, 4.95 + high];
    let sign = Skin::new(neon(s), WHITE);
    s.b.picture(sign, &middle, face, 0.12, [0.0, 0.0, 1.0, 1.0]);
    let black = s.paint(0x141416);
    let clock = middle.moved(0.0, LOBBY + 3.35, 0.06);
    s.b.bar(black, &clock, -0.36, 0.36, -0.14, 0.14, -0.05, 0.05, 0);
    let digits = Style::Digits(red_digits(s.p));
    s.clocks.push((clock.moved(0.0, 0.0, 0.054), digits));
    let text = Text::new(Font::Sans, 0.17, rgb(0x202224));
    s.p.label(
        &mut s.b,
        &middle.moved(0.0, LOBBY + 2.86, 0.05),
        "3175",
        &text,
    );
}

/// White wall which riders on the escalators face.
fn ahead() -> Frame {
    let w = well();
    let across = (w[1] - w[2]).normalize();
    Frame::wall(w[2].extend(0.0), (w[2] + across).extend(0.0))
}

/// Middles of the four screens on that wall, from the left.
pub(crate) fn screens() -> [Frame; 4] {
    let w = well();
    let middle = ahead().moved(w[1].distance(w[2]) / 2.0, LOBBY + 2.5, 0.065);
    [-1.5, -0.5, 0.5, 1.5].map(|i| middle.moved(i * 0.69, 0.0, 0.0))
}

fn inside(s: &mut Stage) {
    let white = s.paint(0xeceae4);
    let red = s.paint(0xa9222a);
    let tile = s.tint(Surface::Sidewalk, 0xbdb9b1);
    let w = well();
    let hole: Vec<[f32; 2]> = w.iter().rev().map(|p| p.to_array()).collect();
    let floor = Polygon {
        outer: HALL.to_vec(),
        holes: vec![hole],
    };
    s.b.sky = 200;
    s.b.floor(tile, &floor, LOBBY, true);
    s.b.floor(white, &polygon(&ring(&HALL)), CEILING, false);

    // White wall ahead of the escalators, and a red wall at the left.
    let ahead = ahead();
    let wide = w[1].distance(w[2]);
    s.b.rect(white, &ahead, 0.0, wide + 4.6, LOBBY, CEILING, 0.0);
    let left = Frame::wall(w[3].extend(0.0), w[2].extend(0.0));
    let run = w[2].distance(w[3]);
    s.b.rect(red, &left, 0.0, run, LOBBY, CEILING, 0.0);
    s.b.rect(white, &left.flipped(), -run, 0.0, LOBBY, CEILING, 0.12);
    let end = left.moved(0.0, 0.0, -0.12);
    let cap = Frame::wall(end.o, left.o);
    s.b.rect(white, &cap, 0.0, 0.12, LOBBY, CEILING, 0.0);
    let (back, len) = wall(HALL[1], HALL[0]);
    s.b.rect(white, &back, 0.0, len, LOBBY, CEILING, 0.0);
    let (side, len) = wall([11.72, -26.9], [11.72, LEG]);
    s.b.rect(red, &side, 0.0, len, LOBBY, CEILING, 0.0);

    let steel = s.p.steel;
    for x in [20.25, 22.95] {
        let u = HALL[1][0] - x;
        s.b.bar(
            steel,
            &back,
            u - 0.66,
            u + 0.66,
            LOBBY,
            LOBBY + 2.25,
            0.0,
            0.03,
            skip::BACK,
        );
        let void = s.p.void;
        s.b.rect(void, &back, u - 0.01, u + 0.01, LOBBY, LOBBY + 2.13, 0.034);
    }
    let black = s.paint(0x17181a);
    for f in screens() {
        s.b.bar(
            black,
            &f,
            -0.345,
            0.345,
            -0.625,
            0.625,
            -0.06,
            -0.004,
            skip::BACK,
        );
    }

    // Rails with mesh beside the well.
    let mesh = Skin::new(s.p.chain_link, rgb(0x2b2d2f));
    let rail = Frame::wall(w[0].extend(LOBBY), w[1].extend(LOBBY));
    for v in [0.06, 1.04, 1.3] {
        s.b.bar(black, &rail, 0.0, run, v, v + 0.05, -0.06, -0.01, 0);
    }
    s.b.rect(mesh, &rail, 0.0, run, 0.1, 1.05, -0.035);
    for i in 0..=7 {
        let u = run * i as f32 / 7.0;
        s.b.bar(
            black,
            &rail,
            u - 0.025,
            u + 0.025,
            0.0,
            1.35,
            -0.06,
            -0.01,
            skip::BOTTOM,
        );
    }
    let bin = s.paint(0xa8202a);
    for y in [-23.6, -24.4] {
        let shape = [(0.22, 0.0), (0.29, 0.1), (0.29, 0.82), (0.0, 0.9)];
        s.b.lathe(bin, Vec3::new(15.4, y, LOBBY), &shape, 12);
    }
    let lamp = s.p.lamp(Lamp::Ceiling);
    for x in [14.0, 17.5, 21.0] {
        for y in [-13.2, -24.2] {
            s.b.disc(lamp, Vec3::new(x, y, CEILING - 0.02), Vec3::NEG_Z, 0.16, 12);
        }
    }
    s.b.sky = 255;
    // Two sculptures of bent tube hang behind the glass.
    if s.near() {
        let mut r = Rng::at(3.1, 7.5);
        for (c, size) in [([13.6, -12.8, 3.7], 0.85), ([14.2, -14.6, 4.0], 1.05)] {
            tangle(s, Vec3::from(c), size, &mut r);
            let wire = [Vec3::from(c), Vec3::from(c).with_z(CEILING)];
            s.b.pipe(steel, &wire, 0.006, 4);
        }
    }
}
