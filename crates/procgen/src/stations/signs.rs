//! RTD's signs at stations: white letters on a black field with one curved
//! edge, in a gray panel with the logo in the corner.

use glam::Vec2;

use super::{Call, stops};
use crate::kit::{Builder, Color, Frame, Skin, WHITE, rgb};
use crate::palette::{Align, Font, Logo, Palette, Text};
use crate::props::{face, rounded};

pub(super) const BLACK: Color = rgb(0x1d1f22);
pub(super) const GRAY: Color = rgb(0xb3b9b5);
const INK: Color = rgb(0xeeeeea);
/// Steps of a curved edge.
const BEND: usize = 8;

fn steps() -> impl DoubleEndedIterator<Item = f32> {
    (0..=BEND).map(|i| i as f32 / BEND as f32)
}

/// Field `[u0, v0, u1, v1]` whose head and foot fall toward the right.
fn draped([u0, v0, u1, v1]: [f32; 4], drop: f32) -> Vec<Vec2> {
    let u = |t: f32| u0 + (u1 - u0) * t;
    let foot = steps().map(|t| Vec2::new(u(t), v0 + drop * (1.0 - t).powi(2)));
    let head = steps().rev().map(|t| Vec2::new(u(t), v1 - drop * t * t));
    foot.chain(head).collect()
}

/// Cuts a line longer than `most` letters at the space closest to the middle.
fn rows(s: &str, most: usize) -> Vec<&str> {
    let mid = s.len() / 2;
    let spaces = s.char_indices().filter(|c| c.1 == ' ').map(|c| c.0);
    match spaces.min_by_key(|i| i.abs_diff(mid)) {
        Some(i) if s.chars().count() > most => vec![&s[..i], &s[i + 1..]],
        _ => vec![s],
    }
}

/// Arrow `size` meters tall about the origin, which points up, or `turn`
/// radians to the left of that.
pub(super) fn arrow(b: &mut Builder, s: Skin, f: &Frame, size: f32, turn: f32) {
    let half = [
        (0.0, 0.5),
        (0.45, 0.08),
        (0.45, -0.15),
        (0.11, 0.16),
        (0.11, -0.5),
    ];
    let left = half[1..].iter().rev().map(|(u, v)| (-u, *v));
    let spin = Vec2::from_angle(turn) * size;
    let shape: Vec<Vec2> = half
        .iter()
        .copied()
        .chain(left)
        .map(|(u, v)| spin.rotate(Vec2::new(u, v)))
        .collect();
    face(b, s, f, &shape);
}

/// White picture on a colored disc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Symbol {
    Bus,
    Train,
}

pub(super) fn symbol(b: &mut Builder, p: &Palette, f: &Frame, r: f32, which: Symbol) {
    let color = p.painted(rgb(match which {
        Symbol::Bus => 0x1f69ad,
        Symbol::Train => 0x2f6b47,
    }));
    b.disc(color, f.at(0.0, 0.0, 0.01), f.n, r, 28);
    let mut mark = |s: Skin, [a, z]: [f32; 2], [lo, hi]: [f32; 2], d: f32| {
        b.rect(s, f, a * r, z * r, lo * r, hi * r, 0.01 + d);
    };
    let white = p.painted(WHITE);
    match which {
        Symbol::Train => {
            mark(white, [-0.16, 0.16], [0.5, 0.72], 0.002);
            mark(white, [-0.36, 0.36], [-0.42, 0.52], 0.002);
            mark(color, [-0.24, 0.24], [0.02, 0.32], 0.004);
            mark(color, [-0.24, -0.12], [-0.3, -0.18], 0.004);
            mark(color, [0.12, 0.24], [-0.3, -0.18], 0.004);
            mark(white, [-0.5, 0.5], [-0.62, -0.52], 0.002);
        }
        Symbol::Bus => {
            mark(white, [-0.48, 0.48], [-0.42, 0.6], 0.002);
            mark(color, [-0.3, 0.3], [0.42, 0.5], 0.004);
            mark(color, [-0.38, 0.38], [-0.08, 0.34], 0.004);
            mark(color, [-0.38, -0.24], [-0.3, -0.2], 0.004);
            mark(color, [0.24, 0.38], [-0.3, -0.2], 0.004);
            mark(white, [-0.4, -0.22], [-0.6, -0.42], 0.002);
            mark(white, [0.22, 0.4], [-0.6, -0.42], 0.002);
        }
    }
}

/// Title in two weights, e.g., `UNION STATION` bold and `PAVILION` black, with
/// the baseline and the alignment point at the frame's origin.
pub(super) fn pair(b: &mut Builder, p: &Palette, f: &Frame, [light, heavy]: [&str; 2], t: Text) {
    let first = Text {
        font: Font::Sans,
        align: Align::Left,
        ..t
    };
    let last = Text {
        font: Font::Black,
        ..first
    };
    let gap = 0.45 * t.height;
    let [a, z] = [p.measure(&first, light), p.measure(&last, heavy)];
    let start = match t.align {
        Align::Left => 0.0,
        Align::Center => -(a + gap + z) / 2.0,
        Align::Right => -(a + gap + z),
    };
    p.label(b, &f.moved(start, 0.0, 0.0), light, &first);
    p.label(b, &f.moved(start + a + gap, 0.0, 0.0), heavy, &last);
}

/// Plate of a gate: a black field with `GATE` and the letter, and a box for
/// each route.  The plate reaches from `u0` to `u1` and is `h` meters tall.
#[allow(clippy::too_many_arguments)]
pub(super) fn gate(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    [u0, u1, h]: [f32; 3],
    letter: &str,
    calls: &[Call],
    id: Option<&str>,
    fine: bool,
) {
    let w = u1 - u0;
    let mid = (u0 + u1) / 2.0;
    face(b, p.sheeted(GRAY), f, &rounded([u0, 0.0, u1, h], [0.03; 4]));
    let g = f.moved(mid, 0.0, 0.002);
    let e = 0.03;
    let field = draped([-w / 2.0 + e, 0.05 * h, w / 2.0 - e, h - 0.03], 0.075 * h);
    face(b, p.sheeted(BLACK), &g, &field);
    let short = letter.chars().count() < 2;
    let size = if short { 0.24 * h } else { 0.17 * h };
    let foot = 0.84 * h - size;
    let big = Text::new(Font::Black, size, INK);
    let at = g.moved(0.0, foot, 0.0);
    p.label_within(b, &at, letter, &big, 0.82 * w);
    if !fine {
        return;
    }
    p.logo(
        b,
        &g.moved(w / 2.0 - 0.075, h - 0.042, 0.0),
        Logo::OlderRed,
        0.036,
    );
    let t = Text::new(Font::Black, 0.036 * h, INK).oblique().track(0.02);
    p.label(b, &g.moved(-0.01, 0.862 * h, 0.0), "GATE", &t);
    let step = 0.105 * h;
    let mut v = foot - 0.03 * h - step;
    for call in calls.iter().take(4) {
        let (x, tall) = (w / 2.0 - e - 0.018, step - 0.012 * h);
        let box_ = rounded([-x, v, x, v + tall], [0.008; 4]);
        face(b, p.sheeted(INK), &g.moved(0.0, 0.0, 0.001), &box_);
        let l = 0.003;
        let inside = rounded([-x + l, v + l, x - l, v + tall - l], [0.006; 4]);
        face(b, p.sheeted(BLACK), &g.moved(0.0, 0.0, 0.002), &inside);
        let t = Text::new(Font::Black, 0.036 * h, INK).track(0.02);
        let at = g.moved(0.0, v + tall * 0.5, 0.0);
        p.label_within(b, &at, &call.route, &t, 1.8 * x);
        let t = Text::new(Font::Sans, 0.0145 * h, INK).oblique().track(0.02);
        let places = if call.places.is_empty() {
            stops::title(&call.headsign)
        } else {
            call.places.clone()
        };
        let lines = rows(&places, 20);
        for (i, row) in lines.iter().enumerate() {
            let v = v + tall
                * if lines.len() > 1 {
                    0.3 - 0.21 * i as f32
                } else {
                    0.17
                };
            p.label_within(b, &g.moved(0.0, v, 0.0), row, &t, 1.85 * x);
        }
        v -= step;
    }
    // "No smoking within 25 feet", a bus, and the stop's number.
    let red = p.sheeted(rgb(0xc4232f));
    let o = g.moved(-w / 2.0 + 0.1, 0.125 * h, 0.001);
    let pill = rounded([-0.03, -0.03, 0.115, 0.03], [0.029; 4]);
    face(b, p.sheeted(INK), &o, &pill);
    b.disc(red, o.at(0.0, 0.0, 0.001), o.n, 0.026, 16);
    b.disc(p.sheeted(INK), o.at(0.0, 0.0, 0.002), o.n, 0.02, 16);
    b.panel(p.sheeted(BLACK), &o, [-0.013, -0.003, 0.013, 0.004], 0.003);
    let t = Text::new(Font::Sans, 0.0105, BLACK);
    for (i, row) in ["WITHIN", "25", "FEET"].into_iter().enumerate() {
        p.label(b, &o.moved(0.07, 0.01 - 0.0155 * i as f32, 0.0), row, &t);
    }
    stops::bus(
        b,
        p,
        &g.moved(w / 2.0 - 0.085, 0.06 * h, 0.003),
        0.07,
        false,
        [red, p.sheeted(INK)],
    );
    if let Some(id) = id {
        let r = [-w / 2.0 + 0.015, 0.008, -w / 2.0 + 0.145, 0.044];
        b.panel(p.sheeted(WHITE), &g, r, 0.003);
        let t = Text::new(Font::Sans, 0.024, BLACK);
        let at = g.moved((r[0] + r[2]) / 2.0, 0.0145, 0.003);
        p.label_within(b, &at, id, &t, 0.12);
    }
}

/// Post or wall sign for Park-n-Ride lots: `rows` of the name and the address
/// on white under the red oval with a car, a bus, and a train.
pub(super) fn park(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    [w, h]: [f32; 2],
    list: &[&str],
    address: &str,
    fine: bool,
) {
    let u = w / 2.0;
    let white = p.sheeted(rgb(0xf2f3f1));
    let red = p.sheeted(rgb(0xb8202f));
    face(b, white, f, &rounded([-u, 0.0, u, h], [0.05; 4]));
    let g = f.moved(0.0, 0.72 * h, 0.003);
    let [a, c] = [0.42 * w, 0.185 * h];
    let oval: Vec<Vec2> = (0..32)
        .map(|i| Vec2::from_angle(std::f32::consts::TAU * i as f32 / 32.0) * Vec2::new(a, c))
        .collect();
    face(b, red, &g, &oval);
    if !fine {
        return;
    }
    oval_vehicles(b, [white, red], &g.moved(0.0, 0.0, 0.002), [a, c]);
    let ink = rgb(0x18191b);
    let t = Text::new(Font::Din, 0.072 * h, ink);
    p.label_within(
        b,
        &f.moved(0.0, 0.43 * h, 0.003),
        "Park-n-Ride",
        &t,
        0.78 * w,
    );
    let t = Text::new(Font::Din, 0.06 * h, ink);
    for (i, row) in list.iter().enumerate() {
        let v = 0.315 * h - 0.085 * h * i as f32;
        p.label_within(b, &f.moved(0.0, v, 0.003), row, &t, 0.82 * w);
    }
    p.logo(
        b,
        &f.moved(-0.27 * w, 0.085 * h, 0.003),
        Logo::OlderRed,
        0.045 * h,
    );
    let t = Text::new(Font::Din, 0.03 * h, ink).align(Align::Left);
    p.label_within(
        b,
        &f.moved(-0.14 * w, 0.07 * h, 0.003),
        address,
        &t,
        0.55 * w,
    );
}

/// Fronts of a car, a bus, and a train, cut out of an oval with the half axes
/// `[a, c]`.
fn oval_vehicles(b: &mut Builder, [white, red]: [Skin; 2], g: &Frame, [a, c]: [f32; 2]) {
    let at = |r: [f32; 4]| [r[0] * a, r[1] * c, r[2] * a, r[3] * c];
    let mut shape = |r: [f32; 4], top: f32, skin, d: f32| {
        let corner = top * a;
        let shape = rounded(at(r), [0.0, 0.0, corner, corner]);
        face(b, skin, &g.moved(0.0, 0.0, d), &shape);
    };
    // The car, cut off by the edge of the oval.
    shape([-0.88, -0.42, -0.6, 0.1], 0.1, white, 0.0);
    shape([-0.84, -0.06, -0.68, 0.04], 0.03, red, 0.001);
    // The bus.
    shape([-0.54, -0.56, 0.13, 0.55], 0.05, white, 0.0);
    shape([-0.49, -0.1, 0.08, 0.45], 0.03, red, 0.001);
    for u in [-0.5, -0.04] {
        shape([u, -0.72, u + 0.13, -0.5], 0.0, white, 0.0);
    }
    // The train on the track.
    shape([0.19, -0.54, 0.8, 0.76], 0.07, white, 0.0);
    shape([0.24, 0.1, 0.74, 0.66], 0.04, red, 0.001);
    for (v, x) in [(-0.62, 0.13), (-0.73, 0.17), (-0.84, 0.21)] {
        shape([0.47 - x, v - 0.025, 0.47 + x, v + 0.025], 0.0, white, 0.0);
    }
    for (u, v) in [
        (-0.68, -0.24),
        (-0.44, -0.33),
        (0.03, -0.33),
        (0.33, -0.27),
        (0.65, -0.27),
    ] {
        let q = g.at(u * a, v * c, 0.002);
        b.disc(red, q, g.n, 0.045 * a, 12);
    }
}
