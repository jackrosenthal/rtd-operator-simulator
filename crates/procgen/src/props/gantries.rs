//! Beams over freeways, with guide signs, toll signs, and lane displays.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use glam::{Vec2, Vec3};
use rtd_core::world::{BridgePanel, PanelColor, PanelFace, Side, SignBridge, SignColumn};

use super::Site;
use super::items::{face, galvanized, rounded};
use super::signs::green;
use crate::kit::{Builder, Color, Frame, Skin, WHITE, rgb};
use crate::palette::{Align, Font, Ink, Palette, Text};

const PIPE: f32 = 0.265;
/// Radius of the bends from the posts into the beam.
const BEND: f32 = 3.2;
/// Face of a panel in front of the beam's middle.
const OUT: f32 = 0.45;
/// Least room between the pavement and a panel.
const CLEAR: f32 = 5.3;

const INK: Color = rgb(0x101112);
const YELLOW: Color = rgb(0xf7b500);
const HOUSING: Color = rgb(0x17191b);
const AMBER: Color = rgb(0xff8a1c);
const PURPLE: Color = rgb(0x6d2a7c);

pub(super) fn bridge(s: &mut Site, at: Vec3, heading: f32, g: &SignBridge) {
    let pal = &s.lib.palette;
    let f = Frame::facing(s.local(at), heading);
    for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
        if g.truss {
            truss(b, pal, &f, g, fine);
        } else {
            beam(b, pal, &f, g, fine);
        }
        for p in &g.panels {
            let (f, u) = if p.back {
                (f.flipped(), -p.at)
            } else {
                (f, p.at)
            };
            let f = f.moved(u, g.height, 0.0);
            panel(b, pal, &f, g, p, fine);
        }
    }
}

fn beam(b: &mut Builder, pal: &Palette, f: &Frame, g: &SignBridge, fine: bool) {
    let skin = pal.painted(rgb(0x8a9093));
    let (bends, sides) = if fine { (8, 14) } else { (3, 6) };
    let at_end = |end: f32| g.posts.iter().find(move |p| (p[0] - end).abs() < 0.1);
    let corner = |end: f32, inward: f32, z: f32| {
        let turn = (0..=bends).map(move |i| {
            let (sin, cos) = (FRAC_PI_2 * i as f32 / bends as f32).sin_cos();
            let u = end + inward * BEND * (1.0 - cos);
            f.at(u, g.height - BEND * (1.0 - sin), 0.0)
        });
        std::iter::once(f.at(end, z, 0.0)).chain(turn)
    };
    let mut path: Vec<Vec3> = Vec::new();
    match at_end(g.from) {
        Some(p) => path.extend(corner(g.from, 1.0, p[1])),
        None => path.push(f.at(g.from, g.height, 0.0)),
    }
    match at_end(g.to) {
        Some(p) => path.extend(
            corner(g.to, -1.0, p[1])
                .collect::<Vec<_>>()
                .into_iter()
                .rev(),
        ),
        None => path.push(f.at(g.to, g.height, 0.0)),
    }
    b.pipe(skin, &path, PIPE, sides);
    for [u, z] in &g.posts {
        let foot = f.at(*u, *z, 0.0);
        if (u - g.from).abs() >= 0.1 && (u - g.to).abs() >= 0.1 {
            b.pipe(skin, &[foot, f.at(*u, g.height, 0.0)], PIPE, sides);
        }
        // The post stands on a pedestal as tall as the barrier.
        let base = Frame { o: foot, ..*f };
        let block = pal.flat(rgb(0x8f8f88));
        b.bar(block, &base, -0.42, 0.42, -0.3, 0.85, -0.5, 0.5, 0);
        if fine {
            b.bar(skin, &base, -0.38, 0.38, 0.85, 0.91, -0.38, 0.38, 0);
            for side in [FRAC_PI_2, -FRAC_PI_2] {
                let front = base.turned(side);
                b.panel(pal.sheeted(YELLOW), &front, [-0.36, 0.55, 0.36, 0.72], 0.43);
            }
        }
    }
    if fine {
        // Bolted flanges join the sections.
        let (a, z) = (g.from + BEND + 0.25, g.to - BEND - 0.25);
        let n = ((z - a) / 11.0).round().max(1.0);
        for i in 0..=n as u32 {
            let u = a + (z - a) * i as f32 / n;
            let ring = [f.at(u - 0.07, g.height, 0.0), f.at(u + 0.07, g.height, 0.0)];
            b.pipe(skin, &ring, PIPE + 0.09, sides);
        }
    }
}

/// Flat truss on two posts.
fn truss(b: &mut Builder, pal: &Palette, f: &Frame, g: &SignBridge, fine: bool) {
    let skin = pal.painted(rgb(0x8a9093));
    let (low, high) = (g.height - 0.7, g.height + 0.7);
    let sides = if fine { 10 } else { 4 };
    for v in [low, high] {
        b.pipe(
            skin,
            &[f.at(g.from, v, 0.0), f.at(g.to, v, 0.0)],
            0.1,
            sides,
        );
    }
    let n = ((g.to - g.from) / 1.8).round().max(1.0) as u32;
    let u = |i: u32| g.from + (g.to - g.from) * i as f32 / n as f32;
    for i in 0..n {
        let ends = if i % 2 == 0 { [low, high] } else { [high, low] };
        let web = [f.at(u(i), ends[0], 0.0), f.at(u(i + 1), ends[1], 0.0)];
        b.pipe(skin, &web, 0.05, if fine { 6 } else { 3 });
    }
    for [u, z] in &g.posts {
        b.pipe(skin, &[f.at(*u, *z, 0.0), f.at(*u, high, 0.0)], 0.2, sides);
    }
}

/// Draws one panel, with the frame on the middle of the beam.
fn panel(b: &mut Builder, pal: &Palette, f: &Frame, g: &SignBridge, p: &BridgePanel, fine: bool) {
    let w = p.width;
    let steel: Skin = galvanized();
    match &p.face {
        _ if sheeting(p) => {
            let h = height(pal, p);
            let front = f.moved(0.0, low(g, h), OUT);
            match &p.face {
                PanelFace::Toll { prices } => toll(b, pal, &front, w, h, prices),
                PanelFace::Split { columns } => split(b, pal, &front, [w, h], columns),
                _ => guide(b, pal, &front, p),
            }
            let back = front.moved(0.0, 0.0, -0.03).flipped();
            b.panel(pal.steel, &back, [-w / 2.0, 0.0, w / 2.0, h], 0.0);
            if fine {
                let v = low(g, h);
                for u in [-w * 0.3, w * 0.3] {
                    let (v0, v1) = (v + 0.1, v + h - 0.1);
                    b.bar(steel, f, u - 0.06, u + 0.06, v0, v1, PIPE, OUT - 0.03, 0);
                }
            }
        }
        PanelFace::Board => {
            display(b, pal, f, [w, 2.4], [PIPE, 0.8]);
        }
        PanelFace::Lane { hung: false } => {
            display(b, pal, f, [w, 1.1], [PIPE, 0.55]);
        }
        PanelFace::Shoulder { hung: false } => {
            display(b, pal, f, [w, 1.8], [PIPE, 0.6]);
        }
        PanelFace::Shoulder { hung: true } => {
            let mid = f.moved(0.0, 4.0 - g.height, 0.0);
            display(b, pal, &mid, [w, 1.8], [PIPE, 0.6]);
        }
        PanelFace::Lane { hung: true } => {
            // Hangs below the panels which cover the beam here.
            let over = g.panels.iter().filter(|q| {
                sheeting(q) && q.back == p.back && (q.at - p.at).abs() < (q.width + w) / 2.0
            });
            let top = over
                .map(|q| low(g, height(pal, q)) - 0.05)
                .fold(-1.0, f32::min);
            let mid = f.moved(0.0, top - w / 2.0, 0.0);
            display(b, pal, &mid, [w, w], [0.0, 0.25]);
            if fine {
                for u in [-w * 0.32, w * 0.32] {
                    let rod = [
                        f.at(u, top - w, -0.05),
                        f.at(u, PIPE + 0.05, -0.05),
                        f.at(u, PIPE + 0.05, PIPE + 0.05),
                        f.at(u, 0.0, PIPE + 0.05),
                    ];
                    b.pipe(steel, &rod, 0.035, 6);
                }
            }
        }
        PanelFace::Catwalk if fine => catwalk(b, f, g, p),
        PanelFace::Camera if fine => {
            b.pipe(
                steel,
                &[f.at(0.0, 0.0, 0.3), f.at(0.0, -2.0, 0.3)],
                0.025,
                5,
            );
            let case = pal.painted(rgb(0xcfc8b4));
            b.bar(case, f, -0.09, 0.09, -2.25, -2.0, 0.1, 0.55, 0);
        }
        PanelFace::Reader if fine => {
            let u = w / 2.0;
            for u in [-u, u] {
                b.pipe(steel, &[f.at(u, 0.0, 0.3), f.at(u, -2.3, 0.3)], 0.03, 5);
            }
            for v in [-1.2, -2.3] {
                b.pipe(steel, &[f.at(-u, v, 0.3), f.at(u, v, 0.3)], 0.03, 5);
            }
            let antenna = pal.painted(rgb(0xd9d8d2));
            for u in [-u * 0.6, u * 0.6] {
                b.bar(antenna, f, u - 0.35, u + 0.35, -2.7, -2.4, 0.2, 0.42, 0);
            }
        }
        _ => {}
    }
}

fn sheeting(p: &BridgePanel) -> bool {
    matches!(
        p.face,
        PanelFace::Guide { .. } | PanelFace::Split { .. } | PanelFace::Toll { .. }
    )
}

/// Lower edge of a panel from the middle of the beam.
fn low(g: &SignBridge, h: f32) -> f32 {
    (-h / 2.0).max(CLEAR - g.height)
}

/// Dark display about the frame's origin, in a housing of the given depths.
fn display(b: &mut Builder, pal: &Palette, f: &Frame, [w, h]: [f32; 2], [d0, d1]: [f32; 2]) {
    let (u, v) = (w / 2.0, h / 2.0);
    let case = pal.painted(rgb(0x3a3d3f));
    b.bar(case, f, -u, u, -v, v, d0, d1, 0);
    let (u, v) = (u - 0.05, v - 0.05);
    b.panel(pal.flat(HOUSING), f, [-u, -v, u, v], d1 + 0.012);
}

/// Grating along the foot of a message board, with a rail, and a ladder at the
/// post.
fn catwalk(b: &mut Builder, f: &Frame, g: &SignBridge, p: &BridgePanel) {
    let steel = galvanized();
    let u = p.width / 2.0;
    let (v, d0, d1) = (-1.35, 0.8, 1.6);
    b.bar(steel, f, -u, u, v - 0.06, v, d0, d1, 0);
    let n = (p.width / 1.8).ceil();
    for i in 0..=n as u32 {
        let u = -u + p.width * i as f32 / n;
        b.pipe(steel, &[f.at(u, v, d1), f.at(u, v + 1.05, d1)], 0.02, 4);
        b.bar(steel, f, u - 0.03, u + 0.03, v - 0.14, v - 0.06, 0.0, d1, 0);
    }
    for up in [0.55, 1.05] {
        b.pipe(steel, &[f.at(-u, v + up, d1), f.at(u, v + up, d1)], 0.02, 4);
    }
    let foot = 3.0 - g.height;
    for u in [u - 0.45, u] {
        b.pipe(steel, &[f.at(u, foot, d0), f.at(u, v + 1.05, d0)], 0.025, 4);
    }
    let rungs = ((v - foot) / 0.3) as u32;
    for i in 0..rungs {
        let v = foot + 0.15 + i as f32 * 0.3;
        b.pipe(steel, &[f.at(u - 0.45, v, d0), f.at(u, v, d0)], 0.012, 4);
    }
}

#[derive(Clone, Copy)]
enum Mark<'a> {
    Word(&'a str),
    Shield(&'a str),
    /// Counterclockwise from up.
    Arrow(f32),
    /// Points at the lane below.
    Down,
    Plane,
}

/// One line of a sign.  Sizes are in meters before `scale`.
struct Row<'a> {
    marks: Vec<Mark<'a>>,
    capital: f32,
    size: Vec2,
    scale: f32,
}

const GAP: f32 = 0.22;
/// Between the lines of a sign.
const LEAD: f32 = 0.27;
const MARGIN: f32 = 0.32;
const STRIP: f32 = 0.85;
const BANNER: f32 = 0.7;
/// Room which a large arrow takes beside the lines.
const BESIDE: f32 = 1.25;

fn marks(mut text: &str) -> Vec<Mark<'_>> {
    let mut out = Vec::new();
    while !text.is_empty() {
        let at = text.find(['[', '↑', '↓', '↗', '✈']).unwrap_or(text.len());
        let word = text[..at].trim();
        if !word.is_empty() {
            out.push(Mark::Word(word));
        }
        text = &text[at..];
        let Some(c) = text.chars().next() else { break };
        let mut used = c.len_utf8();
        out.push(match c {
            '↑' => Mark::Arrow(0.0),
            '↓' => Mark::Down,
            '↗' => Mark::Arrow(-FRAC_PI_4),
            '✈' => Mark::Plane,
            _ => {
                used = text.find(']').map_or(text.len(), |i| i + 1);
                Mark::Shield(text[1..used].trim_end_matches(']'))
            }
        });
        text = &text[used..];
    }
    out
}

impl Mark<'_> {
    fn size(self, pal: &Palette, capital: f32) -> Vec2 {
        match self {
            Mark::Word(w) => Vec2::new(pal.text_width(Font::Highway, capital, w), capital),
            Mark::Shield(name) => Vec2::new(shield_width(name), 1.0) * 0.86,
            Mark::Arrow(turn) if turn == -FRAC_PI_4 => Vec2::splat(0.75),
            Mark::Arrow(_) => Vec2::new(0.62, 0.75),
            Mark::Down => Vec2::new(0.72, 0.6),
            Mark::Plane => Vec2::splat(0.62),
        }
    }
}

impl<'a> Row<'a> {
    fn new(pal: &Palette, text: &'a str, capital: f32) -> Self {
        let marks = marks(text);
        let sizes = marks.iter().map(|m| m.size(pal, capital));
        let size = sizes.fold(Vec2::new(-GAP, 0.0), |a, s| {
            Vec2::new(a.x + s.x + GAP, a.y.max(s.y))
        });
        Row {
            marks,
            capital,
            size,
            scale: 1.0,
        }
    }

    /// Draws the line about the frame's origin.
    fn draw(&self, b: &mut Builder, pal: &Palette, f: &Frame, ink: Color) {
        let mut u = -self.size.x * self.scale / 2.0;
        for m in &self.marks {
            let size = m.size(pal, self.capital) * self.scale;
            let at = f.moved(u + size.x / 2.0, 0.0, 0.0);
            match *m {
                Mark::Word(w) => {
                    let at = at.moved(0.0, -size.y / 2.0, 0.0);
                    pal.label(b, &at, w, &lettering(size.y, ink));
                }
                Mark::Shield(name) => shield(b, pal, &at, name, size.y),
                Mark::Arrow(turn) => {
                    let long = if turn == -FRAC_PI_4 { 1.2 } else { 1.0 };
                    face(b, pal.sheeted(ink), &at, &arrow(size.y * long, turn));
                }
                Mark::Down => face(b, pal.sheeted(ink), &at, &down(size.y)),
                Mark::Plane => face(b, pal.sheeted(ink), &at, &plane(size.y)),
            }
            u += size.x + GAP * self.scale;
        }
    }
}

fn lettering(height: f32, color: Color) -> Text {
    let ink = if color == INK {
        Ink::Paint
    } else {
        Ink::Reflective
    };
    Text::new(Font::Highway, height, color).ink(ink)
}

/// Lines of a guide sign, sized for the panel.
fn rows<'a>(pal: &Palette, p: &'a BridgePanel) -> Vec<Row<'a>> {
    let PanelFace::Guide {
        color, rows, arrow, ..
    } = &p.face
    else {
        return Vec::new();
    };
    let beside = if arrow.is_some() { BESIDE } else { 0.0 };
    let room = p.width - MARGIN * 1.6 - beside;
    // Names of places have small letters.
    let place = |r: &str| {
        let words = r.split('[').next().unwrap_or_default();
        words.chars().any(char::is_lowercase)
    };
    let mut out: Vec<Row> = rows
        .iter()
        .map(|r| {
            let capital = match color {
                _ if place(r) => 0.42,
                PanelColor::Toll if !r.contains("MILE") => 0.38,
                _ => 0.3,
            };
            Row::new(pal, r, capital)
        })
        .collect();
    let widest = out
        .iter()
        .filter(|r| r.capital > 0.31)
        .map(|r| r.size.x)
        .fold(0.0, f32::max);
    let shared = (room / widest.max(0.1)).clamp(0.5, 1.15);
    for r in &mut out {
        let fits = (room / r.size.x).min(1.0);
        r.scale = if r.capital > 0.31 { shared } else { fits };
    }
    out
}

/// Whole height of a sign, without the tab.
fn height(pal: &Palette, p: &BridgePanel) -> f32 {
    match &p.face {
        PanelFace::Guide {
            color,
            arrow,
            strip,
            ..
        } => {
            let rows = rows(pal, p);
            let lines: f32 = rows.iter().map(|r| r.size.y * r.scale + LEAD).sum();
            let least = if arrow.is_some() { 1.7 } else { 0.0 };
            let banner = if *color == PanelColor::Toll {
                BANNER
            } else {
                0.0
            };
            let strip = if strip.is_some() { STRIP } else { 0.0 };
            (lines - LEAD + 2.0 * MARGIN).max(least) + banner + strip
        }
        PanelFace::Split { .. } => 3.3,
        PanelFace::Toll { prices } => 2.6 + 1.1 * prices.len() as f32,
        _ => 0.0,
    }
}

/// Rounded panel with a border, from the lower left to the upper right.
fn field(b: &mut Builder, pal: &Palette, f: &Frame, r: [f32; 4], fill: Color, line: Color) {
    let [u0, v0, u1, v1] = r;
    let radius = 0.09 * (u1 - u0).min(v1 - v0).min(2.8);
    let mut layer = |inset: f32, d: f32, color| {
        let shape = rounded(
            [u0 + inset, v0 + inset, u1 - inset, v1 - inset],
            [(radius - inset).max(0.02); 4],
        );
        face(b, pal.sheeted(color), &f.moved(0.0, 0.0, d), &shape);
    };
    // Black borders stand in from the edge, and white ones do not.
    if line == INK {
        layer(0.0, 0.0, fill);
        layer(0.03, 0.006, line);
        layer(0.07, 0.012, fill);
    } else {
        layer(0.0, 0.0, line);
        layer(0.05, 0.012, fill);
    }
}

/// A guide sign with the frame at the middle of the lower edge.
fn guide(b: &mut Builder, pal: &Palette, f: &Frame, p: &BridgePanel) {
    let PanelFace::Guide {
        color,
        arrow: beside,
        strip,
        tab,
        ..
    } = &p.face
    else {
        return;
    };
    let green = green(pal, false).color;
    let (fill, ink) = match color {
        PanelColor::Green | PanelColor::Toll => (green, WHITE),
        PanelColor::Blue => (rgb(0x0a4f9c), WHITE),
        PanelColor::White => (WHITE, INK),
    };
    let (u, mut top) = (p.width / 2.0, height(pal, p));
    if let Some(tab) = tab {
        let (fill, ink) = if tab.starts_with("EXIT") {
            (green, WHITE)
        } else {
            (YELLOW, INK)
        };
        let text = lettering(0.3, ink);
        let w = pal.text_width(Font::Highway, 0.3, tab) + 0.5;
        // Tabs stand on the side of the exit.
        let mid = if ink == INK { w / 2.0 - u } else { u - w / 2.0 };
        let at = f.moved(mid, top, 0.0);
        field(b, pal, &at, [-w / 2.0, 0.0, w / 2.0, 0.6], fill, ink);
        pal.label(b, &at.moved(0.0, 0.15, 0.016), tab, &text);
    }
    if *color == PanelColor::Toll {
        let at = f.moved(0.0, top - BANNER, 0.0);
        field(b, pal, &at, [-u, 0.0, u, BANNER], YELLOW, INK);
        pal.label(
            b,
            &at.moved(0.0, 0.18, 0.016),
            "TOLL",
            &lettering(0.34, INK),
        );
        top -= BANNER;
    }
    let mut low = 0.0;
    if let Some(strip) = strip {
        field(b, pal, f, [-u, 0.0, u, STRIP], YELLOW, INK);
        let mut row = Row::new(pal, strip, 0.3);
        row.scale = ((p.width - 0.4) / row.size.x).min(1.0);
        row.draw(b, pal, &f.moved(0.0, STRIP / 2.0, 0.016), INK);
        low = STRIP;
    }
    field(b, pal, f, [-u, low, u, top], fill, ink);
    let f = f.moved(0.0, 0.0, 0.016);
    let mut middle = 0.0;
    if let Some(side) = beside {
        let sign = match side {
            Side::Left => -1.0,
            Side::Right => 1.0,
        };
        middle = -sign * BESIDE / 2.0;
        let at = f.moved(sign * (u - 0.85), (low + top) / 2.0, 0.0);
        face(
            b,
            pal.sheeted(ink),
            &at,
            &arrow(1.35, -sign * FRAC_PI_4 * 0.8),
        );
    }
    let rows = rows(pal, p);
    let lines: f32 = rows.iter().map(|r| r.size.y * r.scale).sum();
    let gap = LEAD * (rows.len() - 1) as f32;
    let mut v = (low + top + lines + gap) / 2.0;
    for r in rows {
        let h = r.size.y * r.scale;
        r.draw(b, pal, &f.moved(middle, v - h / 2.0, 0.0), ink);
        v -= h + LEAD;
    }
}

/// A sign with several columns, with the frame at the middle of the lower edge.
fn split(b: &mut Builder, pal: &Palette, f: &Frame, [w, h]: [f32; 2], columns: &[SignColumn]) {
    const FOOT: f32 = 0.12;
    let white = pal.sheeted(WHITE);
    field(
        b,
        pal,
        f,
        [-w / 2.0, 0.0, w / 2.0, h],
        green(pal, false).color,
        WHITE,
    );
    let f = f.moved(0.0, 0.0, 0.016);
    let mut left = -w / 2.0;
    for c in columns {
        if c.line {
            b.panel(white, &f, [left - 0.025, h - 1.65, left + 0.025, h], 0.0);
        }
        let mid = f.moved(left + c.width / 2.0, 0.0, 0.0);
        let mut v = h - 0.27;
        for row in &c.rows {
            let row = Row::new(pal, row, 0.36);
            row.draw(b, pal, &mid.moved(0.0, v - row.size.y / 2.0, 0.0), WHITE);
            v -= row.size.y + 0.2;
        }
        if let Some(at) = c.foot.find(['↑', '↱', '⑂']) {
            let (before, rest) = c.foot.split_at(at);
            let arrow = rest.chars().next().unwrap_or_default();
            let foot = mid.moved(0.0, FOOT, 0.0);
            if arrow != '↱' {
                face(b, white, &foot, &mirrored(&ahead(1.4)));
            }
            if arrow != '↑' {
                let straight = if arrow == '⑂' { 0.3 } else { 0.45 };
                face(b, white, &foot, &bent(straight));
            }
            let after = &rest[arrow.len_utf8()..];
            for (word, side) in [(before.trim(), -1.0), (after.trim(), 1.0)] {
                if word.is_empty() {
                    continue;
                }
                let u = pal.text_width(Font::Highway, 0.25, word) / 2.0 + 0.12;
                let at = foot.moved(side * (u + 0.27), 0.0, 0.0);
                b.panel(pal.sheeted(YELLOW), &at, [-u, 0.0, u, 0.38], 0.0);
                let at = at.moved(0.0, 0.065, 0.004);
                pal.label(b, &at, word, &lettering(0.25, INK));
            }
        }
        left += c.width;
    }
}

/// Prices of the express lanes, with the frame at the middle of the lower edge.
fn toll(b: &mut Builder, pal: &Palette, f: &Frame, w: f32, h: f32, prices: &[[String; 2]]) {
    let u = w / 2.0;
    let green = green(pal, false).color;
    let split = h - 0.85;
    field(b, pal, f, [-u, 0.0, u, split], WHITE, INK);
    field(b, pal, f, [-u, split, u, h], green, WHITE);
    let f = f.moved(0.0, 0.0, 0.016);
    let black = |size: f32| lettering(size, INK);
    let head = f.moved(0.0, h - 0.6, 0.0);
    pal.label(b, &head, "EXPRESS LANE", &lettering(0.34, WHITE));
    let line = h - 1.3;
    badge(b, pal, &f.moved(-0.95, line, 0.0), false);
    pal.label(
        b,
        &f.moved(0.45, line - 0.15, 0.0),
        "TOLL TO",
        &black(0.3).align(Align::Left),
    );
    let (left, screen) = (-u + 0.35, 2.5);
    let right = u - 0.3 - screen;
    for (i, [place, price]) in prices.iter().enumerate() {
        let mid = f.moved(0.0, h - 2.15 - 1.1 * i as f32, 0.0);
        let mut start = left;
        let mut name = place.as_str();
        if let Some((route, rest)) = place.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let size = 0.62;
            let half = shield_width(route) * size / 2.0;
            shield(b, pal, &mid.moved(start + half, 0.0, 0.0), route, size);
            start += half * 2.0 + 0.2;
            name = rest.trim();
        }
        let lines: Vec<&str> = name.split('|').collect();
        for (k, line) in lines.iter().enumerate() {
            let v = ((lines.len() - 1) as f32 / 2.0 - k as f32) * 0.46 - 0.16;
            let text = black(0.32).align(Align::Left);
            let room = right - start - 0.15;
            pal.label_within(b, &mid.moved(start, v, 0.0), line, &text, room);
        }
        let mid = mid.moved(right + screen / 2.0, 0.0, 0.0);
        let s = screen / 2.0;
        b.panel(pal.flat(HOUSING), &mid, [-s, -0.4, s, 0.4], 0.0);
        let text = Text::new(Font::Sans, 0.5, AMBER).ink(Ink::Display);
        pal.label_within(b, &mid.moved(0.0, -0.25, 0.006), price, &text, screen - 0.3);
    }
    b.panel(pal.sheeted(INK), &f, [-u + 0.07, 0.83, u - 0.07, 0.87], 0.0);
    let text = black(0.3).align(Align::Right);
    pal.label(b, &f.moved(0.1, 0.3, 0.0), "HOV 3+ USE", &text);
    badge(b, pal, &f.moved(1.5, 0.45, 0.0), true);
}

/// Mark of the toll agency.  The one for carpools ends with a plus sign.
fn badge(b: &mut Builder, pal: &Palette, f: &Frame, plus: bool) {
    let (u, v, lean) = (1.1, 0.22, 0.06);
    let slab = |u0: f32, u1: f32| {
        [
            Vec2::new(u0 - lean, -v),
            Vec2::new(u1 - lean, -v),
            Vec2::new(u1 + lean, v),
            Vec2::new(u0 + lean, v),
        ]
    };
    face(b, pal.sheeted(PURPLE), f, &slab(-u, u));
    let text = lettering(0.24, WHITE);
    let front = f.moved(0.0, -0.11, 0.006);
    pal.label_within(b, &front, "ExpressToll", &text, 1.95);
    if plus {
        face(b, pal.sheeted(YELLOW), f, &slab(u + 0.03, u + 0.45));
        let at = f.moved(u + 0.24, -0.13, 0.006);
        pal.label(b, &at, "+", &lettering(0.34, INK));
    }
}

/// Arrow about the origin, `h` long, turned counterclockwise from up.
fn arrow(h: f32, turn: f32) -> Vec<Vec2> {
    const HALF: [[f32; 2]; 4] = [[0.0, 0.5], [0.36, 0.06], [0.28, -0.03], [0.09, 0.14]];
    let mut shape: Vec<Vec2> = HALF.map(Vec2::from).to_vec();
    shape.push(Vec2::new(0.09, -0.5));
    turned(mirrored(&shape), h, turn)
}

/// Short arrow with a wide head, about the origin.
fn down(h: f32) -> Vec<Vec2> {
    const HALF: [[f32; 2]; 5] = [
        [0.0, 0.5],
        [0.6, -0.02],
        [0.6, -0.2],
        [0.14, 0.02],
        [0.14, -0.5],
    ];
    turned(mirrored(&HALF.map(Vec2::from)), h, TAU / 2.0)
}

/// Right half of a slim arrow which points up from the origin.
fn ahead(h: f32) -> [Vec2; 4] {
    [[0.0, h], [0.25, h - 0.4], [0.11, h - 0.36], [0.11, 0.0]].map(Vec2::from)
}

/// Slim arrow from the origin which bends to the right after `straight`.
fn bent(straight: f32) -> Vec<Vec2> {
    const RADIUS: f32 = 0.5;
    const TURN: f32 = 1.3;
    let edge = |r: f32| {
        (0..=8).map(move |i| {
            let (sin, cos) = (TURN * i as f32 / 8.0).sin_cos();
            Vec2::new(RADIUS - r * cos, straight + r * sin)
        })
    };
    let (sin, cos) = TURN.sin_cos();
    let end = Vec2::new(RADIUS - RADIUS * cos, straight + RADIUS * sin);
    let head = [[-0.25, 0.0], [0.0, 0.4], [0.25, 0.0]];
    let head = head.map(|q| end + Vec2::from_angle(-TURN).rotate(q.into()));
    std::iter::once(Vec2::new(-0.11, 0.0))
        .chain(edge(RADIUS + 0.11))
        .chain(head)
        .chain(edge(RADIUS - 0.11).rev())
        .chain([Vec2::new(0.11, 0.0)])
        .collect()
}

/// Airliner from above, climbing to the right.
fn plane(h: f32) -> Vec<Vec2> {
    const HALF: [[f32; 2]; 10] = [
        [0.0, 0.5],
        [0.06, 0.42],
        [0.06, 0.16],
        [0.48, -0.12],
        [0.48, -0.22],
        [0.06, -0.08],
        [0.05, -0.32],
        [0.18, -0.42],
        [0.18, -0.5],
        [0.0, -0.45],
    ];
    turned(mirrored(&HALF.map(Vec2::from)), h, -FRAC_PI_4)
}

fn turned(shape: Vec<Vec2>, h: f32, turn: f32) -> Vec<Vec2> {
    let turn = Vec2::from_angle(turn);
    shape.into_iter().map(|q| turn.rotate(q) * h).collect()
}

/// Closes an outline whose right half runs from the top down.
fn mirrored(half: &[Vec2]) -> Vec<Vec2> {
    let left = half.iter().rev().filter(|q| q.x > 0.0);
    let left = left.map(|q| Vec2::new(-q.x, q.y));
    half.iter().copied().chain(left).collect()
}

/// Width of a route's shield one meter tall.
fn shield_width(name: &str) -> f32 {
    let digits = name.chars().filter(char::is_ascii_digit).count();
    match digits {
        0 => 1.3,
        3.. => 1.22,
        _ => 1.0,
    }
}

/// Route shield `h` tall about the frame's origin, e.g., `US 36`.
pub(super) fn shield(b: &mut Builder, pal: &Palette, f: &Frame, name: &str, h: f32) {
    const INTERSTATE: [[f32; 2]; 9] = [
        [0.0, 0.42],
        [0.16, 0.47],
        [0.3, 0.44],
        [0.4, 0.46],
        [0.47, 0.2],
        [0.48, -0.04],
        [0.41, -0.25],
        [0.25, -0.41],
        [0.0, -0.5],
    ];
    const US: [[f32; 2]; 10] = [
        [0.0, 0.44],
        [0.15, 0.4],
        [0.3, 0.5],
        [0.46, 0.32],
        [0.41, 0.17],
        [0.47, 0.0],
        [0.48, -0.17],
        [0.38, -0.33],
        [0.18, -0.4],
        [0.0, -0.5],
    ];
    let wide = shield_width(name) * h;
    let sized = |half: &[[f32; 2]], k: f32| -> Vec<Vec2> {
        let half: Vec<Vec2> = half.iter().map(|q| Vec2::from(*q) * k).collect();
        let shape = mirrored(&half).into_iter();
        shape.map(|q| q * Vec2::new(wide, h)).collect()
    };
    let over = |k: f32| f.moved(0.0, 0.0, 0.006 * k);
    let (kind, number) = name.split_once([' ', '-']).unwrap_or(("", name));
    let mut digits = |v: f32, cap: f32, color| {
        let text = lettering(cap * h, color);
        let at = f.moved(0.0, v * h, 0.012);
        pal.label_within(b, &at, number, &text, wide * 0.74);
    };
    match kind {
        "I" => {
            digits(-0.27, 0.42, WHITE);
            face(b, pal.sheeted(WHITE), f, &sized(&INTERSTATE, 1.0));
            face(
                b,
                pal.sheeted(rgb(0x0b3f8f)),
                &over(1.0),
                &sized(&INTERSTATE, 0.93),
            );
            const BAND: [[f32; 2]; 5] = [
                [0.0, 0.39],
                [0.16, 0.435],
                [0.28, 0.41],
                [0.37, 0.42],
                [0.42, 0.23],
            ];
            face(
                b,
                pal.sheeted(rgb(0xb3202a)),
                &over(1.5),
                &sized(&BAND, 1.0),
            );
        }
        "US" => {
            digits(-0.2, 0.44, INK);
            face(b, pal.sheeted(INK), f, &sized(&US, 1.0));
            face(b, pal.sheeted(WHITE), &over(1.0), &sized(&US, 0.93));
        }
        "CO" => {
            digits(-0.42, 0.42, INK);
            let (u, v) = (wide / 2.0, h / 2.0);
            b.panel(pal.sheeted(INK), f, [-u, -v, u, v], 0.0);
            let e = 0.03 * h;
            b.panel(pal.sheeted(WHITE), f, [e - u, e - v, u - e, v - e], 0.005);
            // The state's flag.
            let blue = pal.sheeted(rgb(0x123f8c));
            for [v0, v1] in [[0.34, 0.47], [0.06, 0.19]] {
                b.panel(blue, f, [e - u, v0 * h, u - e, v1 * h], 0.007);
            }
            let ring = |r: f32| -> Vec<Vec2> {
                let corner = |i: u32| Vec2::from_angle(TAU * i as f32 / 14.0) * r * h;
                (0..14).map(corner).collect()
            };
            let c = f.moved(-0.08 * wide, 0.265 * h, 0.009);
            face(b, pal.sheeted(rgb(0xb3202a)), &c, &ring(0.15));
            let c = c.moved(0.0, 0.0, 0.002);
            b.panel(
                pal.sheeted(WHITE),
                &c,
                [0.05 * h, -0.05 * h, 0.16 * h, 0.05 * h],
                0.0,
            );
            face(
                b,
                pal.sheeted(YELLOW),
                &c.moved(0.0, 0.0, 0.002),
                &ring(0.075),
            );
        }
        _ => {
            // The Northwest Parkway's emblem.
            let (u, v) = (wide / 2.0, h / 2.0);
            let shape = rounded([-u, -v, u, v], [0.12 * h; 4]);
            face(b, pal.sheeted(WHITE), f, &shape);
            let shape = rounded([0.04 - u, 0.04 - v, u - 0.04, v - 0.04], [0.09 * h; 4]);
            face(b, pal.sheeted(rgb(0x1f4f86)), &over(1.0), &shape);
            for (i, word) in name.split(' ').enumerate() {
                let at = f.moved(0.0, (0.08 - 0.42 * i as f32) * h, 0.012);
                pal.label_within(b, &at, word, &lettering(0.3 * h, WHITE), wide * 0.8);
            }
        }
    }
}
