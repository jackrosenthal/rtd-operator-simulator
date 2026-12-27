//! RTD's signs at stations: white letters on a black field with one curved
//! edge, in a gray panel with the logo in the corner.

use glam::Vec2;

use super::{Call, stops};
use crate::kit::{Builder, Color, Frame, Skin, WHITE, rgb};
use crate::palette::{Align, Font, Logo, Palette, Text};
use crate::props::{face, rounded};

pub(super) const BLACK: Color = rgb(0x1d1f22);
pub(super) const GRAY: Color = rgb(0xb3b9b5);
const SAGE: Color = rgb(0xc3d0ca);
const INK: Color = rgb(0xeeeeea);
/// Steps of a curved edge.
const BEND: usize = 8;

fn steps() -> impl DoubleEndedIterator<Item = f32> {
    (0..=BEND).map(|i| i as f32 / BEND as f32)
}

/// Field `[u0, v0, u1, v1]` whose sides lean inward toward the top.
fn swept([u0, v0, u1, v1]: [f32; 4], left: f32, right: f32) -> Vec<Vec2> {
    let v = |t: f32| v0 + (v1 - v0) * t;
    let up = steps().map(|t| Vec2::new(u1 - right * t * t, v(t)));
    let down = steps().rev().map(|t| Vec2::new(u0 + left * t * t, v(t)));
    up.chain(down).collect()
}

/// Field `[u0, v0, u1, v1]` whose head and foot fall toward the right.
fn draped([u0, v0, u1, v1]: [f32; 4], drop: f32) -> Vec<Vec2> {
    let u = |t: f32| u0 + (u1 - u0) * t;
    let foot = steps().map(|t| Vec2::new(u(t), v0 + drop * (1.0 - t).powi(2)));
    let head = steps().rev().map(|t| Vec2::new(u(t), v1 - drop * t * t));
    foot.chain(head).collect()
}

/// Name of a station without the track, e.g., `Sheridan Station`.
pub(super) fn title(raw: &str) -> String {
    let cuts = [
        " Track ",
        " Center Track",
        " [",
        " E-B",
        " W-B",
        " N-B",
        " S-B",
    ];
    let end = cuts.iter().filter_map(|c| raw.find(c)).min();
    let name = raw[..end.unwrap_or(raw.len())]
        .replace(" Stn", " Station")
        .replace("Pena", "Pe\u{f1}a")
        .replace(" / ", "/");
    if name.ends_with(" Station") {
        name
    } else {
        format!("{name} Station")
    }
}

/// Capitals, except in numbers such as `38th`.
fn capitals(s: &str) -> String {
    let word = |w: &str| {
        if w.starts_with(|c: char| c.is_ascii_digit()) {
            w.to_owned()
        } else {
            w.to_uppercase()
        }
    };
    s.split(' ').map(word).collect::<Vec<_>>().join(" ")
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

/// Where a line goes, as signs name the place.
fn destination(c: &Call) -> String {
    let s = stops::title(&c.headsign);
    let r = &c.route;
    let s = [format!("{r}-Line "), format!("{r} Line ")]
        .iter()
        .find_map(|p| s.strip_prefix(p.as_str()))
        .unwrap_or(&s);
    let s = s.strip_prefix("Train ").unwrap_or(s);
    let s = s.strip_prefix("to ").unwrap_or(s);
    match s {
        "Jeffco" | "Federal Ctr" => "Jeffco Government Center".to_owned(),
        // Some trains turn back early.
        "Lincoln" | "Southmoor" => "RidgeGate".to_owned(),
        "Union Station" => s.to_owned(),
        _ if matches!(r.as_str(), "A" | "B" | "G" | "N") => s.to_owned(),
        _ => s.trim_end_matches(" Station").replace(" & ", "\u{b7} "),
    }
}

/// Lines which share a destination, in the order of the lines.
fn columns(calls: &[Call]) -> Vec<(String, Vec<&Call>)> {
    let mut out: Vec<(String, Vec<&Call>)> = Vec::new();
    for c in calls {
        let place = destination(c);
        match out.iter_mut().find(|(p, _)| *p == place) {
            Some((_, lines)) => lines.push(c),
            None => out.push((place, vec![c])),
        }
    }
    out
}

/// A line's letter on the line's color, with a white edge.
fn tile(b: &mut Builder, p: &Palette, f: &Frame, c: &Call, size: f32) {
    let h = size / 2.0;
    let e = h * 0.9;
    let [r, g, k] = c.color;
    b.rect(p.painted(INK), f, -h, h, -h, h, 0.0);
    b.rect(p.painted([r, g, k, 255]), f, -e, e, -e, e, 0.002);
    let t = Text::new(Font::Sans, size * 0.7, WHITE);
    let at = f.moved(0.0, -size * 0.35, 0.0);
    p.label_within(b, &at, &c.route, &t, size * 0.8);
}

/// Tiles from the left end, a rule beneath, and the destination.
fn column(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    (place, lines): &(String, Vec<&Call>),
    (tall, cap, wide): (f32, f32, f32),
    most: usize,
) {
    for (i, c) in lines.iter().enumerate() {
        let u = tall * (0.5 + i as f32);
        tile(b, p, &f.moved(u, tall / 2.0, 0.0), c, tall);
    }
    let e = tall * 0.022;
    let start = tall * lines.len() as f32;
    b.rect(p.painted(INK), f, start, wide.max(start), 0.0, 2.0 * e, 0.0);
    let t = Text::new(Font::Sans, cap, INK)
        .align(Align::Left)
        .track(0.03);
    for (i, row) in rows(place, most).into_iter().enumerate() {
        let v = -cap * (1.35 + 1.45 * i as f32);
        p.label_within(b, &f.moved(0.0, v, 0.0), row, &t, wide);
    }
}

/// Panel with the station's name, `w` by `h` meters, standing on the frame's
/// origin and read from both sides.
pub(super) fn name(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    title: &str,
    [w, h]: [f32; 2],
    fine: bool,
) {
    let u = w / 2.0;
    let e = 0.045 * h;
    b.bar(p.painted(GRAY), f, -u, u, 0.0, h, -0.03, 0.03, 0);
    let title = capitals(title);
    for g in [*f, f.flipped()] {
        let g = g.moved(0.0, 0.0, 0.034);
        let field = [-u + 0.085 * w, e, u - e, h - e];
        face(b, p.painted(BLACK), &g, &swept(field, 0.055 * w, 0.0));
        if !fine {
            continue;
        }
        p.logo(
            b,
            &g.moved(-u + 0.05 * w, 0.8 * h, 0.0),
            Logo::OlderRed,
            0.2 * h,
        );
        let lines = rows(&title, 20);
        let (cap, foot) = match lines.len() {
            1 => (0.26 * h, 0.37 * h),
            _ => (0.27 * h, 0.56 * h),
        };
        let t = Text::new(Font::Heavy, cap, INK).track(0.09).stretch(1.06);
        for (i, row) in lines.into_iter().enumerate() {
            let at = g.moved(0.045 * w, foot - 0.38 * h * i as f32, 0.0);
            p.label_within(b, &at, row, &t, 0.76 * w);
        }
    }
}

/// Name on two posts, as on the W Line.
pub(super) fn standing(b: &mut Builder, p: &Palette, f: &Frame, title: &str, fine: bool) {
    let (black, white) = (p.painted(BLACK), p.painted(rgb(0xdfe2e0)));
    let sides = if fine { 14 } else { 5 };
    for u in [-0.9, 0.9] {
        let q = |v: f32| f.at(u, v, 0.0);
        b.tube(black, q(0.0), q(3.85), 0.057, 0.057, sides, true);
        b.tube(black, q(0.0), q(0.13), 0.12, 0.11, sides, true);
        b.tube(white, q(0.15), q(0.62), 0.059, 0.059, sides, false);
        if fine {
            for v in [1.4, 1.5, 3.56, 3.66, 3.75] {
                b.tube(white, q(v), q(v + 0.045), 0.06, 0.06, sides, true);
            }
        }
    }
    name(b, p, &f.moved(0.0, 2.9, 0.0), title, [3.2, 0.52], fine);
}

/// White disc with the compass letter of the frame's left end.
fn compass(b: &mut Builder, p: &Palette, f: &Frame, r: f32) {
    b.disc(p.painted(BLACK), f.o, f.n, r, 24);
    b.disc(p.painted(INK), f.at(0.0, 0.0, 0.002), f.n, r * 0.9, 24);
    b.disc(p.painted(BLACK), f.at(0.0, 0.0, 0.004), f.n, r * 0.76, 24);
    let letter = if f.r.y < 0.0 { "N" } else { "S" };
    let t = Text::new(Font::Black, r * 0.95, INK);
    p.label(b, &f.moved(0.0, -r * 0.47, 0.0), letter, &t);
}

/// Size of [`lines`].
pub(super) const LINES: [f32; 2] = [3.4, 0.56];

/// Long panel along the track: the lines with their destinations, and the
/// station.  Each face has the lines of the riders in front.
pub(super) fn lines(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    title: &str,
    calls: [&[Call]; 2],
    fine: bool,
) {
    let [w, h] = LINES;
    let u = w / 2.0;
    b.bar(p.painted(GRAY), f, -u, u, 0.0, h, -0.04, 0.04, 0);
    let title = title.trim_end_matches(" Station");
    let title = title.replace(" & ", "\u{b7}").to_uppercase();
    for (g, calls) in [*f, f.flipped()].iter().zip(calls) {
        let columns = columns(calls);
        let g = g.moved(0.0, 0.0, 0.044);
        let field = [-u + 0.2, 0.03, u - 0.03, h - 0.03];
        face(b, p.painted(BLACK), &g, &swept(field, 0.06, 0.17));
        if !fine {
            continue;
        }
        compass(b, p, &g.moved(-u + 0.2, h / 2.0, 0.001), 0.13);
        p.logo(b, &g.moved(u - 0.095, h - 0.085, 0.0), Logo::OlderRed, 0.07);
        let t = Text::new(Font::Narrow, 0.15, INK).align(Align::Right);
        let end = u - 0.27;
        let text = rows(&title, 19);
        let used = text
            .iter()
            .map(|r| p.measure(&t, r).min(1.25))
            .fold(0.0, f32::max);
        for (i, row) in text.iter().enumerate() {
            let v = 0.2 + 0.2 * (text.len() - 1 - i) as f32;
            p.label_within(b, &g.moved(end, v, 0.0), row, &t, 1.25);
        }
        let start = -u + 0.42;
        let step = (end - used - 0.12 - start) / columns.len().max(1) as f32;
        let step = step.min(0.95);
        for (i, c) in columns.iter().enumerate() {
            let at = g.moved(start + step * i as f32, 0.36, 0.0);
            column(b, p, &at, c, (0.13, 0.085, step - 0.1), 9);
        }
    }
}

/// Black panel in a gray frame with a chevron toward where the trains go, the
/// lines, and the destinations, as at commuter rail stations.  Each face has
/// the calls and the way of the trains in front.
pub(super) fn bound(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    calls: [(&[Call], Vec2); 2],
    [w, h]: [f32; 2],
    fine: bool,
) {
    let u = w / 2.0;
    b.bar(p.painted(GRAY), f, -u, u, 0.0, h, -0.03, 0.03, 0);
    for (g, (calls, way)) in [*f, f.flipped()].iter().zip(calls) {
        let columns = columns(calls);
        let g = g.moved(0.0, 0.0, 0.034);
        b.rect(
            p.painted(BLACK),
            &g,
            -u + 0.025,
            u - 0.025,
            0.025,
            h - 0.025,
            0.0,
        );
        if !fine {
            continue;
        }
        // The arrow stands at the end that the trains leave toward.
        let end = if way.dot(g.r.truncate()) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let at = |a: f32, v: f32| Vec2::new(end * (u - a * h), v * h);
        let chevron = [
            at(0.12, 0.5),
            at(0.34, 0.83),
            at(0.52, 0.83),
            at(0.32, 0.5),
            at(0.52, 0.17),
            at(0.34, 0.17),
        ];
        face(b, p.painted(INK), &g.moved(0.0, 0.0, 0.002), &chevron);
        let room = w - 1.1 * h;
        let step = room / columns.len().max(1) as f32;
        let left = if end < 0.0 {
            -u + 0.72 * h
        } else {
            u - 0.72 * h - room
        };
        let t = Text::new(Font::Sans, 0.21 * h, INK).track(0.03);
        for (i, c) in columns.iter().enumerate() {
            let wide = p.measure(&t, &c.0).min(step - 0.15);
            // A single destination stands beside the arrow.
            let at = if end > 0.0 && columns.len() == 1 {
                left + room - wide
            } else {
                left + step * i as f32
            };
            let at = g.moved(at, 0.42 * h, 0.0);
            column(b, p, &at, c, (0.19 * h, 0.21 * h, wide), 40);
        }
        if let ([(_, lines)], true) = (&columns[..], h > 0.4) {
            let c = lines[0];
            let t = Text::new(Font::Sans, 0.09 * h, rgb(0xcfd0cc)).align(Align::Left);
            tile(b, p, &g.moved(-0.12, 0.82 * h, 0.0), c, 0.15 * h);
            p.label(b, &g.moved(-0.05, 0.775 * h, 0.0), "Line", &t);
        }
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
    LightRail,
    MallRide,
    Restrooms,
    FirstAid,
}

pub(super) fn symbol(b: &mut Builder, p: &Palette, f: &Frame, r: f32, which: Symbol) {
    let color = p.painted(rgb(match which {
        Symbol::Bus | Symbol::Restrooms => 0x1f69ad,
        Symbol::Train => 0x2f6b47,
        Symbol::LightRail => 0xd6264a,
        Symbol::MallRide => 0x7d3f8c,
        Symbol::FirstAid => 0xf0f0ec,
    }));
    b.disc(color, f.at(0.0, 0.0, 0.01), f.n, r, 28);
    let mut mark = |s: Skin, [a, z]: [f32; 2], [lo, hi]: [f32; 2], d: f32| {
        b.rect(s, f, a * r, z * r, lo * r, hi * r, 0.01 + d);
    };
    let white = p.painted(WHITE);
    match which {
        Symbol::Train | Symbol::LightRail => {
            mark(white, [-0.16, 0.16], [0.5, 0.72], 0.002);
            mark(white, [-0.36, 0.36], [-0.42, 0.52], 0.002);
            mark(color, [-0.24, 0.24], [0.02, 0.32], 0.004);
            mark(color, [-0.24, -0.12], [-0.3, -0.18], 0.004);
            mark(color, [0.12, 0.24], [-0.3, -0.18], 0.004);
            mark(white, [-0.5, 0.5], [-0.62, -0.52], 0.002);
        }
        Symbol::Bus | Symbol::MallRide => {
            mark(white, [-0.48, 0.48], [-0.42, 0.6], 0.002);
            mark(color, [-0.3, 0.3], [0.42, 0.5], 0.004);
            mark(color, [-0.38, 0.38], [-0.08, 0.34], 0.004);
            mark(color, [-0.38, -0.24], [-0.3, -0.2], 0.004);
            mark(color, [0.24, 0.38], [-0.3, -0.2], 0.004);
            mark(white, [-0.4, -0.22], [-0.6, -0.42], 0.002);
            mark(white, [0.22, 0.4], [-0.6, -0.42], 0.002);
        }
        Symbol::Restrooms => {
            for u in [-0.36, 0.36] {
                mark(white, [u - 0.18, u + 0.18], [-0.12, 0.34], 0.002);
                mark(white, [u - 0.11, u + 0.11], [-0.66, -0.12], 0.002);
                mark(white, [u - 0.1, u + 0.1], [0.42, 0.62], 0.002);
            }
            mark(white, [-0.03, 0.03], [-0.66, 0.62], 0.002);
        }
        Symbol::FirstAid => {
            let red = p.painted(rgb(0xc8262f));
            mark(red, [-0.18, 0.18], [-0.6, 0.6], 0.002);
            mark(red, [-0.6, 0.6], [-0.18, 0.18], 0.002);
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

/// Panel `w` by `h` with a black field, for directions and rules.
fn board(b: &mut Builder, p: &Palette, f: &Frame, [w, h]: [f32; 2], color: Color, fine: bool) {
    let u = w / 2.0;
    let e = 0.035 * w;
    let bow = 0.02 * h;
    let head = steps().map(|t| {
        let x = 1.0 - 2.0 * t;
        Vec2::new(u * x, h - bow * x * x)
    });
    let foot = steps().map(|t| {
        let x = 2.0 * t - 1.0;
        Vec2::new(u * x, bow * x * x)
    });
    let shape: Vec<Vec2> = foot.chain(head).collect();
    face(b, p.painted(color), f, &shape);
    let field = draped([-u + e, 0.05 * h, u - e, h - 0.05 * h], 0.075 * h);
    face(b, p.painted(BLACK), &f.moved(0.0, 0.0, 0.003), &field);
    if fine {
        let at = f.moved(u - 0.13 * w, h - 0.06 * h, 0.002);
        p.logo(b, &at, Logo::OlderRed, 0.068 * w);
    }
}

/// Directions on two black posts with round feet: the way to each place, and
/// the words.
pub(super) fn wayfinding(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    list: &[(Vec2, &str)],
    fine: bool,
) {
    const SIZE: [f32; 2] = [0.95, 1.5];
    let black = p.painted(BLACK);
    let sides = if fine { 10 } else { 4 };
    for u in [-0.36, 0.36] {
        let q = |v: f32| f.at(u, v, 0.0);
        b.tube(black, q(0.0), q(0.9), 0.035, 0.035, sides, false);
        b.tube(black, q(0.0), q(0.1), 0.125, 0.115, sides, true);
    }
    b.bar(
        black,
        &f.moved(0.0, 0.9, 0.0),
        -0.45,
        0.45,
        0.04,
        1.46,
        -0.03,
        0.03,
        0,
    );
    for g in [*f, f.flipped()] {
        let g = g.moved(0.0, 0.85, 0.034);
        board(b, p, &g, SIZE, SAGE, fine);
        if !fine {
            continue;
        }
        let ahead = -g.n.truncate();
        let g = g.moved(-0.36, 1.17, 0.003);
        let t = Text::new(Font::Sans, 0.056, INK)
            .align(Align::Left)
            .track(0.03);
        let mut v = 0.0;
        for (way, words) in list {
            let step = std::f32::consts::FRAC_PI_4;
            let turn = (ahead.angle_to(*way) / step).round() * step;
            let at = g.moved(0.02, v + 0.028, 0.003);
            arrow(b, p.painted(INK), &at, 0.068, turn);
            for row in rows(words, 19) {
                p.label_within(b, &g.moved(0.08, v, 0.0), row, &t, 0.7);
                v -= 0.085;
            }
            v -= 0.075;
        }
    }
}

/// Rules on a lamp post, `[title rows, small rows]`, with the panel's foot at
/// the frame's origin.
pub(super) fn notice(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    [big, small]: [&[&str]; 2],
    fine: bool,
) {
    const SIZE: [f32; 2] = [0.46, 0.7];
    board(b, p, f, SIZE, GRAY, fine);
    let back = f.moved(0.0, 0.0, -0.004).flipped();
    b.rect(p.painted(BLACK), &back, -0.23, 0.23, 0.01, 0.69, 0.0);
    if !fine {
        return;
    }
    let mut v = 0.54;
    let t = Text::new(Font::Black, 0.052, INK).track(0.06);
    for row in big {
        p.label_within(b, &f.moved(0.0, v, 0.003), row, &t, 0.37);
        v -= 0.078;
    }
    let t = Text::new(Font::Narrow, 0.03, INK)
        .align(Align::Left)
        .track(0.03);
    v -= 0.01;
    for row in small {
        // Empty rows separate the rules.
        if !row.is_empty() {
            p.label_within(b, &f.moved(-0.17, v, 0.003), row, &t, 0.35);
        }
        v -= 0.046;
    }
}

/// Timetable in a bowed steel case on two feet, for the station and the lines
/// that call.
pub(super) fn timetable(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    title: &str,
    calls: &[Call],
    fine: bool,
) {
    let steel = p.painted(rgb(0xa9adac));
    for u in [-0.42, 0.42] {
        b.bar(steel, f, u - 0.05, u + 0.05, 0.0, 0.75, -0.05, 0.05, 0);
    }
    b.bar(steel, f, -0.62, 0.62, 0.62, 2.2, -0.09, 0.09, 0);
    for g in [*f, f.flipped()] {
        let g = g.moved(0.0, 0.0, 0.092);
        let head: Vec<Vec2> = steps()
            .map(|t| {
                let x = 1.0 - 2.0 * t;
                Vec2::new(0.62 * x, 2.26 - 0.06 * x * x)
            })
            .chain([Vec2::new(-0.62, 2.18), Vec2::new(0.62, 2.18)])
            .collect();
        face(b, steel, &g, &head);
        b.panel(p.painted(BLACK), &g, [-0.51, 0.82, 0.51, 1.98], 0.002);
        b.panel(
            p.painted(rgb(0xe9ecea)),
            &g,
            [-0.48, 0.85, 0.48, 1.95],
            0.004,
        );
        b.panel(p.painted(BLACK), &g, [-0.48, 1.8, 0.48, 1.95], 0.006);
        let color = calls.first().map_or([0x55; 3], |c| c.color);
        let color = p.painted([color[0], color[1], color[2], 255]);
        b.panel(color, &g, [-0.44, 1.38, 0.44, 1.41], 0.006);
        if !fine {
            continue;
        }
        let words = title.trim_end_matches(" Station").replace(" & ", "\u{b7}");
        let t = Text::new(Font::Narrow, 0.055, INK).align(Align::Left);
        p.label_within(b, &g.moved(-0.44, 1.85, 0.002), &words, &t, 0.7);
        for (i, c) in calls.iter().take(4).enumerate() {
            tile(b, p, &g.moved(-0.4 + 0.09 * i as f32, 1.72, 0.006), c, 0.07);
        }
        // The line's map, and columns of times.
        let ink = p.painted(rgb(0x30343a));
        b.panel(ink, &g, [-0.4, 1.548, 0.4, 1.552], 0.006);
        for i in 0..8 {
            let u = -0.4 + 0.8 * i as f32 / 7.0;
            b.disc(ink, g.at(u, 1.55, 0.007), g.n, 0.013, 10);
            b.disc(p.painted(WHITE), g.at(u, 1.55, 0.008), g.n, 0.008, 10);
        }
        let t = Text::new(Font::Narrow, 0.017, rgb(0x30343a));
        for i in 0..8 {
            for k in 0..16 {
                let minutes = 5 * 60 + 4 * i + 15 * (k + 16 * (i / 4));
                let hour = (minutes / 60 + 11) % 12 + 1;
                let u = -0.4 + 0.8 * i as f32 / 7.0;
                let v = 1.35 - 0.029 * k as f32;
                let time = format!("{hour}:{:02}", minutes % 60);
                p.label(b, &g.moved(u, v, 0.0), &time, &t);
            }
        }
        p.logo(b, &g.moved(0.41, 0.875, 0.004), Logo::Red, 0.03);
    }
}

/// Black slab which names a W Line station from top to bottom, between white
/// blocks.
pub(super) fn pillar(b: &mut Builder, p: &Palette, f: &Frame, title: &str, fine: bool) {
    let (black, white) = (p.painted(BLACK), p.painted(rgb(0xe3e6e4)));
    b.bar(black, f, -0.2, 0.2, 0.0, 0.12, -0.1, 0.1, 0);
    b.bar(white, f, -0.23, 0.23, 0.12, 0.6, -0.13, 0.13, 0);
    b.bar(black, f, -0.27, 0.27, 0.6, 2.75, -0.15, 0.15, 0);
    b.bar(white, f, -0.23, 0.23, 2.75, 3.25, -0.13, 0.13, 0);
    if !fine {
        return;
    }
    for g in [*f, f.flipped()] {
        p.logo(b, &g.moved(0.0, 3.05, 0.132), Logo::OlderRed, 0.14);
        let down = Frame {
            o: g.at(-0.05, 2.45, 0.152),
            r: -g.up,
            up: g.r,
            n: g.n,
        };
        let t = Text::new(Font::Heavy, 0.115, INK)
            .align(Align::Left)
            .track(0.09);
        p.label_within(b, &down, &title.to_uppercase(), &t, 1.7);
    }
}

/// End of the light rail lines at Union Station.
pub(super) fn terminal(b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
    let [w, h] = [4.4, 0.5];
    let u = w / 2.0;
    b.bar(p.painted(GRAY), f, -u, u, 0.0, h, -0.04, 0.04, 0);
    for g in [*f, f.flipped()] {
        let g = g.moved(0.0, 0.0, 0.044);
        let field = [-u + 0.145, 0.035, u - 0.055, h - 0.035];
        face(b, p.painted(BLACK), &g, &swept(field, 0.155, 0.0));
        if !fine {
            continue;
        }
        let logo = g.moved(-u + 0.13, h - 0.095, 0.0);
        p.logo(b, &logo, Logo::OlderRed, 0.075);
        let disc = g.moved(-u + 0.46, 0.25, -0.008);
        symbol(b, p, &disc, 0.088, Symbol::LightRail);
        let t = Text::new(Font::Black, 0.11, INK).oblique();
        let left = t.align(Align::Left);
        p.label(b, &g.moved(-u + 0.66, 0.175, 0.0), "UNION STATION", &left);
        let right = t.align(Align::Right);
        p.label(b, &g.moved(u - 0.37, 0.175, 0.0), "END OF LINE", &right);
        let band = [
            (0.29, 0.035),
            (0.145, 0.035),
            (0.055, h / 2.0),
            (0.145, h - 0.035),
            (0.29, h - 0.035),
            (0.22, h / 2.0),
        ];
        let band = band.map(|(x, y)| Vec2::new(u - x, y));
        face(b, p.painted(GRAY), &g.moved(0.0, 0.0, 0.002), &band);
        let letter = if g.r.y > 0.0 { "N" } else { "S" };
        let c = g.moved(u - 0.19, h / 2.0, 0.004);
        b.disc(p.painted(INK), c.o, c.n, 0.09, 24);
        b.disc(p.painted(BLACK), c.at(0.0, 0.0, 0.002), c.n, 0.081, 24);
        let t = Text::new(Font::Black, 0.105, INK).oblique();
        p.label(b, &c.moved(0.0, -0.052, 0.002), letter, &t);
    }
}

/// Black panel with one or two lines, in a silver frame, e.g., `Southbound`.
pub(super) fn plain(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    words: &str,
    [w, h]: [f32; 2],
    fine: bool,
) {
    let u = w / 2.0;
    let e = 0.03;
    b.bar(p.painted(rgb(0xb9bcbb)), f, -u, u, 0.0, h, -0.04, 0.04, 0);
    for g in [*f, f.flipped()] {
        b.panel(p.painted(BLACK), &g, [-u + e, e, u - e, h - e], 0.043);
        if fine {
            let t = Text::new(Font::Black, 0.36 * h, INK)
                .track(0.04)
                .stretch(1.05);
            p.label_within(b, &g.moved(0.0, 0.33 * h, 0.044), words, &t, 0.88 * w);
        }
    }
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
        let t = Text::new(Font::Black, 0.028, BLACK);
        let at = g.moved((r[0] + r[2]) / 2.0, 0.0125, 0.003);
        p.label_within(b, &at, id, &t, 0.12);
    }
}

/// Gate sign over a bus lane at Union Station, about the frame's origin.
pub(super) fn lane_gate(b: &mut Builder, p: &Palette, f: &Frame, gate: &str) {
    let (u, v) = (0.38, 0.425);
    b.bar(p.painted(rgb(0xd9dbd8)), f, -u, u, -v, v, -0.03, 0.03, 0);
    let field = draped([-0.325, -0.19, 0.325, 0.38], 0.05);
    for f in [*f, f.flipped()] {
        face(b, p.painted(BLACK), &f.moved(0.0, 0.0, 0.032), &field);
        let g = f.moved(0.0, 0.0, 0.036);
        p.label(
            b,
            &g.moved(0.0, 0.16, 0.0),
            "GATE",
            &Text::new(Font::Sans, 0.12, INK),
        );
        let t = Text::new(Font::Sans, 0.22, INK);
        p.label_within(b, &g.moved(0.0, -0.135, 0.0), gate, &t, 0.58);
        p.logo(b, &g.moved(0.27, 0.38, 0.0), Logo::OlderRed, 0.035);
    }
}

/// Post or wall sign for Park-n-Ride lots: `rows` of the name and the address
/// on white under the red oval with a car and a bus.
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
    let g = f.moved(0.0, 0.78 * h, 0.003);
    let [a, c] = [0.375 * w, 0.205 * h];
    let oval: Vec<Vec2> = (0..32)
        .map(|i| Vec2::from_angle(std::f32::consts::TAU * i as f32 / 32.0) * Vec2::new(a, c))
        .collect();
    face(b, red, &g, &oval);
    if !fine {
        return;
    }
    oval_vehicles(b, [white, red], &g.moved(0.0, 0.0, 0.002), [a, c]);
    let ink = rgb(0x18191b);
    let t = Text::new(Font::Black, 0.074 * h, ink);
    p.label_within(
        b,
        &f.moved(0.0, 0.475 * h, 0.003),
        "Park-n-Ride",
        &t,
        0.7 * w,
    );
    let t = Text::new(Font::Sans, 0.063 * h, ink);
    for (i, row) in list.iter().enumerate() {
        let v = 0.388 * h - 0.114 * h * i as f32;
        p.label_within(b, &f.moved(0.0, v, 0.003), row, &t, 0.82 * w);
    }
    p.logo(
        b,
        &f.moved(-0.345 * w, 0.09 * h, 0.003),
        Logo::OlderRed,
        0.056 * h,
    );
    let t = Text::new(Font::Sans, 0.035 * h, ink).align(Align::Left);
    p.label_within(
        b,
        &f.moved(-0.22 * w, 0.068 * h, 0.003),
        address,
        &t,
        0.65 * w,
    );
}

/// Fronts of a car and a bus, cut out of an oval with the half axes `[a, c]`.
fn oval_vehicles(b: &mut Builder, [white, red]: [Skin; 2], g: &Frame, [a, c]: [f32; 2]) {
    let half = Vec2::new(a, c);
    let mut shape = |points: &[[f32; 2]], skin: Skin, d: f32| {
        let points: Vec<Vec2> = points.iter().map(|p| Vec2::from(*p) * half).collect();
        face(b, skin, &g.moved(0.0, 0.0, d), &points);
    };
    let car = [
        [-1.02, -0.7],
        [-0.44, -0.7],
        [-0.44, -0.25],
        [-0.5, -0.08],
        [-0.66, 0.28],
        [-0.72, 0.33],
        [-1.02, 0.33],
    ];
    shape(&car, white, 0.0);
    let glass = [
        [-0.985, -0.12],
        [-0.655, -0.12],
        [-0.74, 0.2],
        [-0.965, 0.2],
    ];
    shape(&glass, red, 0.001);
    let mut plate = |[u0, v0, u1, v1]: [f32; 4], top: f32, skin: Skin, d: f32| {
        let corner = top * a;
        let r = [u0 * a, v0 * c, u1 * a, v1 * c];
        face(
            b,
            skin,
            &g.moved(0.0, 0.0, d),
            &rounded(r, [0.0, 0.0, corner, corner]),
        );
    };
    plate([-0.4, -0.64, 0.68, 0.89], 0.08, white, 0.0);
    plate([-0.31, 0.0, 0.59, 0.8], 0.04, red, 0.001);
    for u in [-0.62, -0.32, 0.46] {
        plate([u, -0.82, u + 0.16, -0.6], 0.0, white, 0.0);
    }
    for [u, v] in [[-0.64, -0.38], [-0.22, -0.3], [0.52, -0.3]] {
        b.disc(red, g.at(u * a, v * c, 0.001), g.n, 0.08 * a, 14);
    }
}

/// Hangs a sign's top edge from the roof `rise` meters above.
pub(super) fn rods(b: &mut Builder, p: &Palette, f: &Frame, u: [f32; 2], rise: f32) {
    for u in u {
        let q = |v: f32| f.at(u, v, 0.0);
        b.tube(p.painted(BLACK), q(0.0), q(rise), 0.013, 0.013, 4, false);
    }
}
