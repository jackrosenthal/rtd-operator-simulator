//! Clocks which show the time of day.  The dial belongs to the building; the
//! hands or digits are a mesh to replace every minute.

use std::f32::consts::TAU;

use glam::{DVec3, Vec2, Vec3};
use rtd_render::{Lod, MeshData};

use crate::kit::{Builder, Frame, Skin};
use crate::palette::{Palette, Text};

/// Minutes in a day.
pub const DAY: u32 = 1440;

#[derive(Clone, Debug)]
pub struct Clock {
    pub origin: DVec3,
    /// Middle of each dial or set of digits, relative to `origin`.  One clock
    /// can show on several sides.
    pub faces: Vec<Frame>,
    pub style: Style,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Style {
    Hands {
        /// From the pivot to the tip of the minute hand.
        reach: f32,
        shape: Shape,
        skin: Skin,
    },
    Digits(Digits),
    /// The time with "AM" or "PM", as on a screen.
    Print(Text),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Straight and blunt.
    Bar,
    /// A leaf near the tip, and a counterweight.
    Spade,
    /// Thin wrought iron with a loop.
    Scroll,
}

/// Seven segments per digit, on a 12-hour clock without a leading zero.
#[derive(Clone, Debug, PartialEq)]
pub struct Digits {
    /// Middle of each digit to the right of the frame.
    pub places: [f32; 4],
    /// Width and height of a digit.
    pub size: [f32; 2],
    /// Meters by which the top leans to the right.
    pub slant: f32,
    /// Thickness of a segment.
    pub stroke: f32,
    pub colon: bool,
    pub on: Skin,
}

/// Clockwise turns of the hour hand and the minute hand from 12.
pub fn turns(minute: u32) -> [f32; 2] {
    let m = (minute % DAY) as f32;
    [(m / 720.0).fract(), (m / 60.0).fract()]
}

/// The hour from 1 to 12, and the minute.
fn civil(minute: u32) -> (u32, u32) {
    let h = minute / 60 % 12;
    (if h == 0 { 12 } else { h }, minute % 60)
}

/// The lit segments, from bit 0: top, upper right, lower right, bottom, lower
/// left, upper left, and middle.
const SEGMENTS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

/// Distance along a hand and half of the width there, as shares of the minute
/// hand's length.
type Outline = &'static [(f32, f32)];

impl Shape {
    /// The hour hand and the minute hand.
    fn outlines(self) -> [Outline; 2] {
        match self {
            Shape::Bar => [
                &[(-0.14, 0.055), (0.62, 0.055)],
                &[(-0.14, 0.04), (1.0, 0.04)],
            ],
            Shape::Spade => [
                &[
                    (-0.2, 0.055),
                    (-0.12, 0.03),
                    (0.34, 0.034),
                    (0.4, 0.075),
                    (0.46, 0.075),
                    (0.55, 0.024),
                    (0.64, 0.0),
                ],
                &[
                    (-0.24, 0.045),
                    (-0.12, 0.024),
                    (0.6, 0.03),
                    (0.7, 0.05),
                    (0.78, 0.032),
                    (1.0, 0.0),
                ],
            ],
            Shape::Scroll => [
                &[
                    (-0.18, 0.05),
                    (-0.1, 0.012),
                    (0.2, 0.014),
                    (0.3, 0.07),
                    (0.42, 0.075),
                    (0.5, 0.014),
                    (0.7, 0.03),
                    (0.76, 0.0),
                ],
                &[
                    (-0.14, 0.04),
                    (-0.08, 0.01),
                    (0.24, 0.012),
                    (0.32, 0.04),
                    (0.4, 0.012),
                    (1.0, 0.006),
                ],
            ],
        }
    }
}

impl Clock {
    pub fn new(origin: DVec3, faces: Vec<Frame>, style: Style) -> Self {
        Self {
            origin,
            faces,
            style,
        }
    }

    /// Turns clocks of one building that look alike into one.
    pub fn join(origin: DVec3, all: Vec<(Frame, Style)>) -> Vec<Self> {
        let mut out: Vec<Self> = Vec::new();
        for (at, style) in all {
            match out.iter_mut().find(|c| c.style == style) {
                Some(c) => c.faces.push(at),
                None => out.push(Self::new(origin, vec![at], style)),
            }
        }
        out
    }

    /// What the clock shows at a minute of the day.
    pub fn mesh(&self, p: &Palette, minute: u32) -> MeshData {
        let mut b = Builder::new();
        for f in &self.faces {
            match &self.style {
                Style::Hands { reach, shape, skin } => {
                    hands(&mut b, *skin, f, *reach, *shape, minute)
                }
                Style::Digits(d) => d.draw(&mut b, f, minute),
                Style::Print(text) => {
                    let (h, m) = civil(minute);
                    let half = if minute % DAY < DAY / 2 { "AM" } else { "PM" };
                    p.label(&mut b, f, &format!("{h}:{m:02} {half}"), text);
                }
            }
        }
        b.finish()
    }

    /// The mesh, which leaves too few pixels to read when far away.
    pub fn lod(&self, p: &Palette, minute: u32) -> Lod {
        Lod {
            mesh: self.mesh(p, minute),
            screen_size: 0.004,
        }
    }
}

/// `f`, turned clockwise as the viewer sees.
pub fn turned(f: &Frame, turns: f32) -> Frame {
    let (s, c) = (turns * TAU).sin_cos();
    Frame {
        r: f.r * c - f.up * s,
        up: f.up * c + f.r * s,
        ..*f
    }
}

fn hands(b: &mut Builder, s: Skin, f: &Frame, reach: f32, shape: Shape, minute: u32) {
    for (k, (turn, outline)) in turns(minute).into_iter().zip(shape.outlines()).enumerate() {
        let g = turned(&f.moved(0.0, 0.0, reach * 0.015 * k as f32), turn);
        for w in outline.windows(2) {
            let [(v0, a), (v1, z)] = [w[0], w[1]];
            let at = |u: f32, v: f32| g.at(u * reach, v * reach, 0.0);
            if z == 0.0 {
                b.tri(s, [at(-a, v0), at(a, v0), at(0.0, v1)]);
            } else {
                b.quad(s, [at(-a, v0), at(a, v0), at(z, v1), at(-z, v1)]);
            }
        }
    }
    b.disc(s, f.at(0.0, 0.0, reach * 0.02), f.n, reach * 0.055, 12);
}

impl Digits {
    /// The mark in each place.
    fn shown(minute: u32) -> [Option<usize>; 4] {
        let (h, m) = civil(minute);
        let tens = (h > 9).then_some(1);
        let digit = |v: u32| Some(v as usize % 10);
        [tens, digit(h), digit(m / 10), digit(m)]
    }

    fn draw(&self, b: &mut Builder, f: &Frame, minute: u32) {
        for (u, digit) in self.places.into_iter().zip(Self::shown(minute)) {
            let lit = digit.map_or(0, |d| SEGMENTS[d]);
            for (i, corners) in self.segments().into_iter().enumerate() {
                if lit >> i & 1 == 0 {
                    continue;
                }
                let [a, p, q, z, r, t] = corners.map(|c| self.at(f, u, c));
                b.quad(self.on, [t, r, q, p]);
                b.tri(self.on, [a, t, p]);
                b.tri(self.on, [z, q, r]);
            }
        }
        if self.colon {
            let u = (self.places[1] + self.places[2]) / 2.0;
            let r = self.stroke / 2.0;
            for v in [-self.size[1] * 0.2, self.size[1] * 0.2] {
                let g = f.moved(u + v / self.size[1] * self.slant, v, 0.0);
                b.rect(self.on, &g, -r, r, -r, r, 0.0);
            }
        }
    }

    /// Six corners of each segment, clockwise from one end.
    fn segments(&self) -> [[Vec2; 6]; 7] {
        let [w, h] = self.size.map(|v| v / 2.0);
        let half = self.stroke / 2.0;
        let (x, y) = (w - half, h - half);
        [
            [(-x, y), (x, y)],
            [(x, 0.0), (x, y)],
            [(x, -y), (x, 0.0)],
            [(-x, -y), (x, -y)],
            [(-x, -y), (-x, 0.0)],
            [(-x, 0.0), (-x, y)],
            [(-x, 0.0), (x, 0.0)],
        ]
        .map(|ends| {
            let [a, z] = ends.map(Vec2::from);
            let along = (z - a).normalize() * half;
            let up = along.perp();
            // A thin gap keeps the segments apart.
            let (a, z) = (a + along * 0.2, z - along * 0.2);
            [
                a,
                a + along + up,
                z - along + up,
                z,
                z - along - up,
                a + along - up,
            ]
        })
    }

    fn at(&self, f: &Frame, u: f32, c: Vec2) -> Vec3 {
        f.at(u + c.x + c.y / self.size[1] * self.slant, c.y, 0.0)
    }

    /// Lines `width` wide around every segment, for a dial which shows them
    /// unlit.
    pub fn outline(&self, b: &mut Builder, s: Skin, f: &Frame, width: f32) {
        for u in self.places {
            for corners in self.segments() {
                let middle = corners.iter().sum::<Vec2>() / 6.0;
                let inner = corners.map(|c| c + (middle - c).normalize() * width * 1.4);
                for i in 0..6 {
                    let k = (i + 1) % 6;
                    let ring = [corners[k], corners[i], inner[i], inner[k]];
                    b.quad(s, ring.map(|c| self.at(f, u, c)));
                }
            }
        }
    }
}

/// Roman numerals that stand on the inner circle of the hours, between two
/// radii.
pub fn numerals(b: &mut Builder, s: Skin, f: &Frame, [r0, r1]: [f32; 2]) {
    let k = (r1 - r0) / 0.36;
    for (h, numeral) in [
        "XII", "I", "II", "III", "IIII", "V", "VI", "VII", "VIII", "IX", "X", "XI",
    ]
    .into_iter()
    .enumerate()
    {
        let g = turned(f, h as f32 / 12.0);
        let mut stroke = |x0: f32, x1: f32, wide: f32| {
            let (x0, x1, w) = (x0 * k, x1 * k, wide * k / 2.0);
            let p = [(x0 - w, r0), (x0 + w, r0), (x1 + w, r1), (x1 - w, r1)];
            b.quad(s, p.map(|(u, v)| g.at(u, v, 0.0)));
        };
        let width = |c: char| if c == 'I' { 0.062 } else { 0.135 };
        let mut x = -numeral.chars().map(width).sum::<f32>() / 2.0;
        for c in numeral.chars() {
            let m = x + width(c) / 2.0;
            match c {
                'I' => stroke(m, m, 0.034),
                'V' => {
                    stroke(m, m - 0.045, 0.036);
                    stroke(m, m + 0.045, 0.016);
                }
                _ => {
                    stroke(m + 0.045, m - 0.045, 0.036);
                    stroke(m - 0.045, m + 0.045, 0.016);
                }
            }
            x += width(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hour_hand_moves_between_the_hours() {
        let degrees = |h: u32, m: u32| turns(h * 60 + m).map(|t| (t * 3600.0).round() / 10.0);
        assert_eq!(degrees(0, 0), [0.0, 0.0]);
        assert_eq!(degrees(3, 30), [105.0, 180.0]);
        assert_eq!(degrees(15, 30), degrees(3, 30));
        // 25:10 of a service day.
        assert_eq!(degrees(25, 10), degrees(1, 10));
        assert_eq!(degrees(23, 59), [359.5, 354.0]);
    }

    #[test]
    fn digits_run_from_one_to_twelve() {
        assert_eq!(Digits::shown(5), [Some(1), Some(2), Some(0), Some(5)]);
        assert_eq!(
            Digits::shown(13 * 60 + 47),
            [None, Some(1), Some(4), Some(7)]
        );
        assert_eq!(Digits::shown(22 * 60), [Some(1), Some(0), Some(0), Some(0)]);
    }
}
