//! Signs which hang on signal arms and stand on posts.

use std::f32::consts::{FRAC_PI_4, TAU};

use glam::Vec2;
use serde::Deserialize;

use super::gantries::shield;
use super::items::{BLACK, CAUTION, face, plate};
use crate::kit::{Builder, Color, Frame, WHITE, rgb};
use crate::palette::{Align, Font, Palette, Text};

const RED: Color = rgb(0xb3202c);

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Regulatory {
    DoNotEnter,
    NoLeft,
    NoRight,
    LeftOnly,
    OneWayLeft,
    OneWayRight,
    /// When people are present.
    NoTurnOnRed,
    NeverTurnOnRed,
    NoTurns,
    ThroughOnly,
    RightOnly,
    KeepLeft,
    KeepRight,
    WrongWay,
    /// The arrow points down to the left, toward the stop bar.
    StopHereLeft,
    StopHereRight,
    /// Yellow diamond on the nose of an island.
    ObjectMarker,
    /// Every lane winds, first to the left, at 25 MPH.
    LanesWind,
    /// Route marker with an arrow up to the right.
    Us36East,
    Us36West,
    /// People cross the ramp ahead on the right.
    PeopleCross,
    /// Plate below another sign.
    BikeAndBusExcepted,
    BusPriority,
}

impl Regulatory {
    /// Meters from top to bottom.
    pub fn height(self) -> f32 {
        match self {
            Self::OneWayLeft | Self::OneWayRight => 0.3,
            Self::BikeAndBusExcepted => 0.38,
            Self::WrongWay => 0.61,
            Self::DoNotEnter | Self::NoLeft | Self::NoRight | Self::NoTurns => 0.76,
            Self::NeverTurnOnRed | Self::KeepLeft | Self::KeepRight => 0.76,
            Self::ObjectMarker => 0.65,
            Self::Us36East | Self::Us36West => 1.4,
            Self::PeopleCross | Self::LanesWind => 1.55,
            Self::StopHereLeft | Self::StopHereRight => 0.91,
            Self::ThroughOnly | Self::RightOnly | Self::LeftOnly => 0.91,
            Self::NoTurnOnRed | Self::BusPriority => 0.91,
        }
    }
}

/// Draws a sign with the center at the frame's origin.
pub(crate) fn draw(b: &mut Builder, p: &Palette, f: &Frame, sign: Regulatory) {
    let on = |d: f32| f.moved(0.0, 0.0, d);
    let blank = |b: &mut Builder, w: f32, h: f32, c: Color| {
        plate(b, p, f, &panel(w, h), c);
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
        Regulatory::LeftOnly | Regulatory::RightOnly => {
            blank(b, 0.76, 0.91, WHITE);
            let side = if sign == Regulatory::LeftOnly {
                1.0
            } else {
                -1.0
            };
            let up = turn(side).map(|q| q + Vec2::Y * 0.12);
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
        Regulatory::NeverTurnOnRed => {
            blank(b, 0.61, 0.76, WHITE);
            let rows = [(0.15, 0.13, "NO"), (-0.05, 0.13, "TURN")];
            words(b, &rows, BLACK, 0.52);
            words(b, &[(-0.25, 0.13, "ON RED")], BLACK, 0.52);
        }
        Regulatory::NoTurns => {
            blank(b, 0.61, 0.76, WHITE);
            let rows = [(0.07, 0.17, "NO"), (-0.2, 0.17, "TURNS")];
            words(b, &rows, BLACK, 0.52);
        }
        Regulatory::ThroughOnly => {
            blank(b, 0.76, 0.91, WHITE);
            face(
                b,
                p.sheeted(BLACK),
                &on(0.003),
                &arrow(0.5, 0.0, [0.0, 0.14]),
            );
            words(b, &[(-0.37, 0.17, "ONLY")], BLACK, 0.66);
        }
        Regulatory::KeepLeft | Regulatory::KeepRight => {
            blank(b, 0.61, 0.76, WHITE);
            let side = if sign == Regulatory::KeepLeft {
                1.0
            } else {
                -1.0
            };
            let flip = |q: [f32; 2]| Vec2::new(q[0] * side, q[1]);
            // The island, and the way around.
            let nose = [
                [0.2, 0.28],
                [0.05, 0.28],
                [0.05, 0.16],
                [0.125, 0.06],
                [0.2, 0.16],
            ];
            face(b, p.sheeted(BLACK), &on(0.003), &nose.map(flip));
            let way = [[0.12, -0.3], [0.12, -0.14], [-0.12, 0.06], [-0.12, 0.16]];
            stroke(b, p, &on(0.003), &way.map(flip), 0.035);
            let tip = [[-0.21, 0.14], [-0.03, 0.14], [-0.12, 0.31]];
            face(b, p.sheeted(BLACK), &on(0.003), &tip.map(flip));
        }
        Regulatory::WrongWay => {
            blank(b, 0.91, 0.61, RED);
            let rows = [(0.05, 0.17, "WRONG"), (-0.2, 0.17, "WAY")];
            words(b, &rows, WHITE, 0.8);
        }
        Regulatory::StopHereLeft | Regulatory::StopHereRight => {
            blank(b, 0.61, 0.91, WHITE);
            let rows = [
                (0.26, 0.14, "STOP"),
                (0.12, 0.09, "HERE ON"),
                (-0.07, 0.14, "RED"),
            ];
            words(b, &rows, BLACK, 0.52);
            let turned = if sign == Regulatory::StopHereLeft {
                2.1
            } else {
                -2.1
            };
            face(
                b,
                p.sheeted(BLACK),
                &on(0.003),
                &arrow(0.4, turned, [0.0, -0.26]),
            );
        }
        Regulatory::ObjectMarker => {
            plate(b, p, f, &diamond(0.32), CAUTION);
            for (i, j) in (0..9).map(|k| (k % 3 - 1, k / 3 - 1)) {
                let c = Vec2::new((i - j) as f32, (i + j) as f32) * 0.085;
                let dot = disc(0.035).into_iter().map(|q| q + c).collect::<Vec<_>>();
                face(b, p.sheeted(BLACK), &on(0.003), &dot);
            }
        }
        Regulatory::LanesWind => {
            let top = f.moved(0.0, 0.25, 0.0);
            plate(b, p, &top, &diamond(0.54), CAUTION);
            for u in [-0.17, 0.0, 0.17] {
                let ink = top.moved(u, 0.0, 0.003);
                let way = [
                    [0.05, -0.22],
                    [0.05, -0.12],
                    [-0.05, -0.02],
                    [-0.05, 0.04],
                    [0.04, 0.12],
                ];
                stroke(b, p, &ink, &way.map(Vec2::from), 0.022);
                let tip = [[-0.02, 0.11], [0.1, 0.11], [0.06, 0.24]];
                face(b, p.sheeted(BLACK), &ink, &tip.map(Vec2::from));
            }
            speed(b, p, &f.moved(0.0, -0.54, 0.0), "25");
        }
        Regulatory::Us36East | Regulatory::Us36West => {
            let way = if sign == Regulatory::Us36East {
                "EAST"
            } else {
                "WEST"
            };
            let rect =
                |w: f32, v0: f32, v1: f32| [[-w, v0], [w, v0], [w, v1], [-w, v1]].map(Vec2::from);
            plate(b, p, f, &rect(0.3, 0.42, 0.7), WHITE);
            plate(b, p, f, &rect(0.3, -0.22, 0.38), BLACK);
            plate(b, p, f, &rect(0.3, -0.7, -0.26), WHITE);
            words(b, &[(0.48, 0.16, way)], BLACK, 0.52);
            shield(b, p, &f.moved(0.0, 0.08, 0.004), "US 36", 0.54);
            let tilt = -std::f32::consts::FRAC_PI_4;
            face(
                b,
                p.sheeted(BLACK),
                &on(0.003),
                &arrow(0.36, tilt, [0.0, -0.48]),
            );
        }
        Regulatory::PeopleCross => {
            let top = f.moved(0.0, 0.25, 0.0);
            plate(b, p, &top, &diamond(0.54), CAUTION);
            let ink = top.moved(0.0, 0.0, 0.003);
            let head: Vec<Vec2> = (disc(0.05).into_iter())
                .map(|q| q + Vec2::new(0.02, 0.24))
                .collect();
            face(b, p.sheeted(BLACK), &ink, &head);
            for limb in [
                [[0.01, 0.17], [0.0, 0.03], [0.0, -0.04]],
                [[0.0, -0.02], [-0.09, -0.14], [-0.13, -0.29]],
                [[0.0, -0.02], [0.08, -0.14], [0.13, -0.28]],
                [[0.01, 0.15], [-0.1, 0.06], [-0.13, -0.04]],
                [[0.01, 0.15], [0.09, 0.05], [0.15, 0.03]],
            ] {
                stroke(b, p, &ink, &limb.map(Vec2::from), 0.03);
            }
            let low = f.moved(0.0, -0.54, 0.0);
            plate(b, p, &low, &panel(0.61, 0.3), CAUTION);
            let way = arrow(0.36, -2.36, [0.0, 0.0]);
            face(b, p.sheeted(BLACK), &low.moved(0.0, 0.0, 0.003), &way);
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

fn diamond(r: f32) -> [Vec2; 4] {
    [[0.0, -r], [r, 0.0], [0.0, r], [-r, 0.0]].map(Vec2::from)
}

fn panel(w: f32, h: f32) -> [Vec2; 4] {
    [[-w, -h], [w, -h], [w, h], [-w, h]].map(|q| Vec2::from(q) / 2.0)
}

/// Yellow plate with a speed.
fn speed(b: &mut Builder, p: &Palette, f: &Frame, mph: &str) {
    plate(b, p, f, &panel(0.46, 0.46), CAUTION);
    let t = Text::new(Font::Highway, 0.2, BLACK).align(Align::Center);
    p.label(b, &f.moved(0.0, -0.03, 0.004), mph, &t);
    let t = Text::new(Font::Highway, 0.075, BLACK).align(Align::Center);
    p.label(b, &f.moved(0.0, -0.16, 0.004), "M.P.H.", &t);
}

/// Arrow `h` long about `center`, turned counterclockwise from straight up.
fn arrow(h: f32, turned: f32, center: [f32; 2]) -> [Vec2; 7] {
    let (stem, wing, neck) = (0.09 * h, 0.27 * h, 0.08 * h);
    [
        [-stem, -h / 2.0],
        [stem, -h / 2.0],
        [stem, neck],
        [wing, neck],
        [0.0, h / 2.0],
        [-wing, neck],
        [-stem, neck],
    ]
    .map(|q| Vec2::from_angle(turned).rotate(Vec2::from(q)) + Vec2::from(center))
}

/// Black line of a half width along a path.
fn stroke(b: &mut Builder, p: &Palette, f: &Frame, path: &[Vec2], half: f32) {
    let side = |i: usize| {
        let a = path[i.saturating_sub(1)];
        let z = path[(i + 1).min(path.len() - 1)];
        (z - a).normalize_or(Vec2::Y).perp() * half
    };
    for i in 1..path.len() {
        let (a, z) = (path[i - 1], path[i]);
        let quad = [a - side(i - 1), z - side(i), z + side(i), a + side(i - 1)];
        face(b, p.sheeted(BLACK), f, &quad);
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
