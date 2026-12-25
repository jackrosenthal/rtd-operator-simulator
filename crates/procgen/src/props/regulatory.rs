//! Regulatory signs which hang on signal arms.

use std::f32::consts::{FRAC_PI_4, TAU};

use glam::Vec2;

use super::items::{BLACK, face, plate};
use crate::kit::{Builder, Color, Frame, WHITE, rgb};
use crate::palette::{Align, Font, Palette, Text};

const RED: Color = rgb(0xb3202c);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Regulatory {
    DoNotEnter,
    NoLeft,
    NoRight,
    LeftOnly,
    OneWayLeft,
    OneWayRight,
    NoTurnOnRed,
    /// Plate below another sign.
    BikeAndBusExcepted,
    BusPriority,
}

/// Draws a sign with the center at the frame's origin.
pub(crate) fn draw(b: &mut Builder, p: &Palette, f: &Frame, sign: Regulatory) {
    let on = |d: f32| f.moved(0.0, 0.0, d);
    let blank = |b: &mut Builder, w: f32, h: f32, c: Color| {
        let shape = [[-w, -h], [w, -h], [w, h], [-w, h]].map(|q| Vec2::from(q) / 2.0);
        plate(b, p, f, &shape, c);
    };
    let words = |b: &mut Builder, rows: &[(f32, f32, &str)], c: Color, width: f32| {
        for &(v, size, row) in rows {
            let t = Text::new(Font::Highway, size, c).align(Align::Center);
            p.label_within(b, &f.moved(0.0, v, 0.006), row, &t, width);
        }
    };
    match sign {
        Regulatory::DoNotEnter => {
            blank(b, 0.76, 0.76, WHITE);
            face(b, p.sheeted(RED), &on(0.003), &disc(0.36));
            let bar = [[-0.28, -0.06], [0.28, -0.06], [0.28, 0.06], [-0.28, 0.06]];
            face(b, p.sheeted(WHITE), &on(0.005), &bar.map(Vec2::from));
            let rows = [(0.12, 0.11, "DO NOT"), (-0.23, 0.11, "ENTER")];
            words(b, &rows, WHITE, 0.5);
        }
        Regulatory::NoLeft | Regulatory::NoRight => {
            blank(b, 0.76, 0.76, WHITE);
            let side = if sign == Regulatory::NoLeft {
                1.0
            } else {
                -1.0
            };
            face(b, p.sheeted(BLACK), &on(0.003), &turn(side));
            ring(b, p, &on(0.005));
            let slash = [[-0.3, -0.03], [0.3, -0.03], [0.3, 0.03], [-0.3, 0.03]]
                .map(|q| Vec2::from_angle(-side * FRAC_PI_4).rotate(Vec2::from(q)));
            face(b, p.sheeted(RED), &on(0.005), &slash);
        }
        Regulatory::LeftOnly => {
            blank(b, 0.76, 0.91, WHITE);
            let up = turn(1.0).map(|q| q + Vec2::Y * 0.12);
            face(b, p.sheeted(BLACK), &on(0.003), &up);
            words(b, &[(-0.37, 0.17, "ONLY")], BLACK, 0.66);
        }
        Regulatory::OneWayLeft | Regulatory::OneWayRight => {
            blank(b, 0.91, 0.3, BLACK);
            let arrow = [
                [0.42, -0.06],
                [0.42, 0.06],
                [-0.24, 0.06],
                [-0.24, 0.12],
                [-0.43, 0.0],
                [-0.24, -0.12],
                [-0.24, -0.06],
            ];
            let side = if sign == Regulatory::OneWayLeft {
                1.0
            } else {
                -1.0
            };
            let arrow = arrow.map(|[x, y]| Vec2::new(x * side, y));
            face(b, p.sheeted(WHITE), &on(0.003), &arrow);
            words(b, &[(-0.035, 0.085, "ONE WAY")], BLACK, 0.55);
        }
        Regulatory::NoTurnOnRed => {
            blank(b, 0.61, 0.91, WHITE);
            let rows = [
                (0.3, 0.11, "NO"),
                (0.165, 0.11, "TURN"),
                (0.03, 0.11, "ON RED"),
                (-0.09, 0.08, "WHEN"),
                (-0.21, 0.08, "PEDS ARE"),
                (-0.33, 0.08, "PRESENT"),
            ];
            words(b, &rows, BLACK, 0.52);
        }
        Regulatory::BikeAndBusExcepted => {
            blank(b, 0.76, 0.38, WHITE);
            let rows = [(0.03, 0.11, "BIKE & BUS"), (-0.13, 0.11, "EXCEPTED")];
            words(b, &rows, BLACK, 0.68);
        }
        Regulatory::BusPriority => {
            blank(b, 0.61, 0.91, WHITE);
            let rows = [
                (0.195, 0.12, "BUS"),
                (0.07, 0.1, "PRIORITY"),
                (-0.32, 0.1, "SIGNAL"),
            ];
            words(b, &rows, BLACK, 0.52);
            let low = f.moved(0.0, -0.08, 0.003);
            face(b, p.sheeted(BLACK), &low, &disc(0.1));
            let bar = [
                [-0.032, -0.07],
                [0.032, -0.07],
                [0.032, 0.07],
                [-0.032, 0.07],
            ];
            face(
                b,
                p.sheeted(WHITE),
                &low.moved(0.0, 0.0, 0.002),
                &bar.map(Vec2::from),
            );
        }
    }
}

fn disc(r: f32) -> Vec<Vec2> {
    (0..28)
        .map(|i| Vec2::from_angle(TAU * i as f32 / 28.0) * r)
        .collect()
}

fn ring(b: &mut Builder, p: &Palette, f: &Frame) {
    let (outer, inner) = (disc(0.35), disc(0.29));
    for i in 0..outer.len() {
        let j = (i + 1) % outer.len();
        face(
            b,
            p.sheeted(RED),
            f,
            &[outer[i], outer[j], inner[j], inner[i]],
        );
    }
}

/// Arrow which rises and bends to the left, or to the right with a `side` of -1.
fn turn(side: f32) -> [Vec2; 9] {
    [
        [0.15, -0.24],
        [0.15, 0.13],
        [-0.06, 0.13],
        [-0.06, 0.2],
        [-0.24, 0.09],
        [-0.06, -0.02],
        [-0.06, 0.05],
        [0.07, 0.05],
        [0.07, -0.24],
    ]
    .map(|[x, y]| Vec2::new(x * side, y))
}
