//! Signs with text that seldom repeats: street names and guide signs.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rtd_core::world::{Prop, PropKind, RoadClass};

use super::Site;
use super::items::{galvanized, post};
use crate::buildings::district::{District, district, in_boulder};
use crate::kit::{Builder, Frame, Skin, WHITE, rgb};
use crate::palette::{Align, Font, Ink, Palette, Text};

pub(super) fn green(p: &Palette, boulder: bool) -> Skin {
    p.sheeted(if boulder {
        rgb(0x14564a)
    } else {
        rgb(0x086b52)
    })
}

/// Name as painted on a blade, with short suffixes.
pub(super) fn blade_name(name: &str) -> String {
    const SHORT: [(&str, &str); 22] = [
        ("Street", "St"),
        ("Avenue", "Ave"),
        ("Boulevard", "Blvd"),
        ("Road", "Rd"),
        ("Drive", "Dr"),
        ("Place", "Pl"),
        ("Parkway", "Pkwy"),
        ("Court", "Ct"),
        ("Lane", "Ln"),
        ("Circle", "Cir"),
        ("Highway", "Hwy"),
        ("Way", "Way"),
        ("Martin Luther King Jr.", "MLK Jr"),
        ("Martin Luther King Jr", "MLK Jr"),
        ("North", "N"),
        ("South", "S"),
        ("East", "E"),
        ("West", "W"),
        ("Northwest", "NW"),
        ("Northeast", "NE"),
        ("Southwest", "SW"),
        ("Southeast", "SE"),
    ];
    let words: Vec<&str> = name
        .split_whitespace()
        .map(|w| SHORT.iter().find(|s| s.0 == w).map_or(w, |s| s.1))
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ")
}

/// Two-sided name blade, centered on the frame's origin and standing on the
/// lower edge.
#[allow(clippy::too_many_arguments)]
pub(super) fn blade(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    name: &str,
    w: f32,
    h: f32,
    letters: f32,
    boulder: bool,
) {
    for f in [f.moved(0.0, 0.0, 0.004), f.flipped().moved(0.0, 0.0, 0.004)] {
        let u = w / 2.0;
        b.panel(p.sheeted(WHITE), &f, [-u, 0.0, u, h], 0.0);
        let e = 0.012;
        b.panel(green(p, boulder), &f, [-u + e, e, u - e, h - e], 0.002);
        let t = Text::new(Font::Highway, letters, WHITE)
            .align(Align::Center)
            .ink(Ink::Reflective);
        p.label_within(
            b,
            &f.moved(0.0, (h - letters) / 2.0, 0.005),
            name,
            &t,
            w - 0.1,
        );
    }
}

/// Meters between signs on the corners of one intersection.
const CORNERS: f32 = 20.0;

pub(super) fn names(s: &mut Site, at: Vec3, names: &[String]) {
    // Where traffic stops, the blades sit above a stop sign.
    let away = |p: &Prop| Vec2::new(p.pos[0], p.pos[1]).distance(at.truncate());
    let props = s.input.tile.props.iter();
    let stop = props
        .filter(|p| p.kind == PropKind::StopSign && away(p) < CORNERS)
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .and_then(|p| s.beside(p.pos, 0.0));
    let at = stop.unwrap_or(at);
    let q = at.truncate();
    let boulder = in_boulder(q) && district(q) != District::Campus;
    let pal = &s.lib.palette;
    let roads = s.input.roads;
    let o = s.local(at);
    let mut z = if stop.is_some() { 3.05 } else { 2.5 };
    let mut b = Builder::new();
    post(&mut b, z + 0.05, true);
    s.near.merge(&b, glam::Affine3A::from_translation(o));
    for name in names.iter().take(2) {
        // Blades run along the street they name.
        let hit = s.streets.nearest(q, 40.0, |c| c <= RoadClass::Residential);
        let along = s
            .streets
            .named(q, 45.0, |n| roads.names[n as usize] == *name)
            .or(hit.map(|h| h.dir));
        let Some(dir) = along else { continue };
        let text = blade_name(name);
        let letters = 0.13;
        let w = (pal.text_width(Font::Highway, letters, &text) + 0.14).clamp(0.6, 1.25);
        let n = dir.perp();
        let f = Frame::facing(o + Vec3::Z * z, n.y.atan2(n.x));
        blade(&mut s.near, pal, &f, &text, w, 0.21, letters, boulder);
        s.far
            .panel(green(pal, boulder), &f, [-w / 2.0, 0.0, w / 2.0, 0.21], 0.0);
        s.far.panel(
            green(pal, boulder),
            &f.flipped(),
            [-w / 2.0, 0.0, w / 2.0, 0.21],
            0.0,
        );
        z += 0.225;
    }
}

/// Splits a guide sign's text into lines of balanced length.
fn lines(text: &str) -> Vec<String> {
    let clean = text.replace([';', '/'], "\n");
    let mut out = Vec::new();
    for part in clean.split('\n').map(str::trim).filter(|s| !s.is_empty()) {
        let mut line = String::new();
        for w in part.split_whitespace() {
            if !line.is_empty() && line.len() + w.len() > 16 {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(w);
        }
        out.push(line);
    }
    out.truncate(4);
    out
}

/// Radius of the bend in the pipe which carries a sign over a freeway.
const BEND: f32 = 1.7;

pub(super) fn guide(s: &mut Site, at: Vec3, heading: f32, text: &str, exit: Option<&str>) {
    let q = at.truncate();
    let pal = &s.lib.palette;
    let road = s.streets.nearest(q, 40.0, |c| c <= RoadClass::Secondary);
    let face = Vec2::from_angle(heading);
    // A cantilever reaches from the shoulder over the right lanes.
    let arm = road.map(|r| {
        let toward = (r.point - q).normalize_or(face.perp());
        (toward, (r.distance - r.half + 5.0).clamp(3.0, 14.0))
    });
    let under_train = arm.is_some_and(|(toward, reach)| {
        (0..=4).any(|k| {
            let p = q + toward * (reach * k as f32 / 4.0);
            let mut tracks = s.streets.tracks(p, 6.0).into_iter();
            tracks.any(|t| (3.5..9.0).contains(&(t.point.z - at.z)))
        })
    });
    let fast = road.is_none_or(|r| r.class <= RoadClass::Trunk) && !under_train;
    let letters = if fast { 0.4 } else { 0.2 };
    let rows = lines(text);
    let widest = rows
        .iter()
        .map(|l| pal.text_width(Font::Highway, letters, l))
        .fold(0.0, f32::max);
    let (w, h) = (
        widest + letters * 1.6,
        rows.len() as f32 * letters * 1.55 + letters * 0.9,
    );
    let o = s.local(at);
    let steel = galvanized();
    let mut center = o;
    let bottom;
    match arm {
        Some((toward, reach)) if fast => {
            center += toward.extend(0.0) * reach;
            bottom = 5.4;
            let mid = bottom + h / 2.0;
            // One pipe, which bends from the post into the arm.
            let pipe = pal.painted(rgb(0x858b8e));
            let out = toward.extend(0.0);
            for (b, n) in [(&mut s.near, 8), (&mut s.far, 2)] {
                let bend = (0..=n).map(|i| {
                    let (sin, cos) = (FRAC_PI_2 * i as f32 / n as f32).sin_cos();
                    o + out * BEND * (1.0 - cos) + Vec3::Z * (mid - BEND + BEND * sin)
                });
                let end = center + out * (w / 2.0) + Vec3::Z * mid;
                let path: Vec<Vec3> = [o].into_iter().chain(bend).chain([end]).collect();
                b.pipe(pipe, &path, 0.2, if n > 2 { 12 } else { 5 });
            }
            center -= face.extend(0.0) * -0.3;
        }
        _ => {
            bottom = 2.1;
            let f = Frame::facing(o, heading);
            for u in [-w * 0.3, w * 0.3] {
                for b in [&mut s.near, &mut s.far] {
                    b.bar(
                        steel,
                        &f,
                        u - 0.04,
                        u + 0.04,
                        0.0,
                        bottom + h,
                        -0.1,
                        -0.02,
                        0,
                    );
                }
            }
        }
    }
    let f = Frame::facing(center + Vec3::Z * bottom, heading);
    let skin = green(pal, false);
    let u = w / 2.0;
    for b in [&mut s.near, &mut s.far] {
        b.panel(pal.sheeted(WHITE), &f, [-u, 0.0, u, h], 0.0);
        let e = letters * 0.09;
        b.panel(skin, &f, [-u + e, e, u - e, h - e], 0.006);
        b.panel(pal.steel, &f.flipped(), [-u, 0.0, u, h], 0.004);
    }
    let t = Text::new(Font::Highway, letters, WHITE)
        .align(Align::Center)
        .ink(Ink::Reflective);
    for (i, row) in rows.iter().enumerate() {
        let v = h - letters * 1.45 - i as f32 * letters * 1.55;
        for b in [&mut s.near, &mut s.far] {
            pal.label(b, &f.moved(0.0, v, 0.012), row, &t);
        }
    }
    if let Some(exit) = exit {
        let label = format!("EXIT {exit}");
        let size = letters * 0.75;
        let tw = pal.text_width(Font::Highway, size, &label) + size;
        let tab = f.moved(u - tw / 2.0, h, 0.0);
        let t = Text { height: size, ..t };
        for b in [&mut s.near, &mut s.far] {
            b.panel(skin, &tab, [-tw / 2.0, 0.0, tw / 2.0, size * 1.6], 0.0);
            pal.label(b, &tab.moved(0.0, size * 0.35, 0.006), &label, &t);
        }
    }
}
