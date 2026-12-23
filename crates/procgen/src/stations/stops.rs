//! Curbside bus stops and lettered gates.

use glam::{Vec2, Vec3};
use rtd_core::world::{PropKind, RoadClass};

use super::Stop;
use crate::buildings::district::{District, district};
use crate::kit::{Builder, Color, Frame, Rng, WHITE, rgb};
use crate::palette::{Align, Font, Logo, Palette, Text};
use crate::props::{Item, Site, galvanized};

/// Red of RTD's stop signs.
const MAROON: Color = rgb(0xa81c38);
const BLACK: Color = rgb(0x17181a);
const ROUTE_BLUE: Color = rgb(0x2f8fd0);

pub(super) fn sign(s: &mut Site, at: Vec3, heading: f32, id: &str) {
    let service = s.service;
    let Some(stop) = service.stop(id) else { return };
    let o = s.local(at);
    let pal = &s.lib.palette;
    if let Some(gate) = &stop.gate {
        // Union Station's gates are doors, not poles.
        if !super::union::inside(at.truncate()) {
            gate_sign(&mut s.near, &mut s.far, pal, o, heading, gate, stop);
        }
        return;
    }
    let mut r = Rng::at(at.x, at.y);
    let h = 2.95;
    s.near
        .tube(galvanized(), o, o + Vec3::Z * h, 0.03, 0.03, 10, false);
    s.near.tube(
        pal.painted(BLACK),
        o + Vec3::Z * (h - 0.01),
        o + Vec3::Z * (h + 0.04),
        0.034,
        0.03,
        10,
        true,
    );
    s.far
        .tube(galvanized(), o, o + Vec3::Z * h, 0.035, 0.035, 4, false);
    // The flag hangs over the curb.
    let f = Frame::facing(o + Vec3::Z * (h - 0.55), heading);
    let toward = s
        .streets
        .nearest(at.truncate(), 20.0, |_| true)
        .map_or(-1.0, |r| {
            let d = (r.point - at.truncate()).extend(0.0);
            if d.dot(f.r) < 0.0 { -1.0 } else { 1.0 }
        });
    let older = r.chance(0.45);
    for (f, side) in [(f, toward), (f.flipped(), -toward)] {
        let f = f.moved(0.0, 0.0, 0.004);
        if older {
            the_ride(&mut s.near, pal, &f, side, stop);
        } else {
            my_stop(&mut s.near, pal, &f, side, stop);
        }
        let (u0, u1) = span(side, 0.035, 0.36);
        s.far.rect(pal.sheeted(MAROON), &f, u0, u1, 0.0, 0.48, 0.0);
    }

    // Busy stops without a shelter get a bench and a can.
    let behind = Vec2::from_angle(heading);
    let road = (-toward) * 1.0;
    let side = f.r.truncate() * road;
    let bench = at.truncate() + behind * 2.6 + side * 0.9;
    let dry = |s: &Site, p: Vec2| s.streets.clearance(p, 4.0) > 0.7;
    // Limits that give the shares of real stops with seats, cans, and shelters:
    // 43%, 24%, and 17%.
    if (13.0..60.0).contains(&stop.boardings) && dry(s, bench) {
        let p = bench.extend(s.ground(bench, at.z));
        let face = -side;
        s.add(Item::Bench, p, face.y.atan2(face.x));
    }
    if stop.boardings > 24.0 {
        let q = at.truncate() + behind * 1.1 + side * 0.7;
        if dry(s, q) {
            let p = q.extend(s.ground(q, at.z));
            s.add(Item::TrashCan, p, heading);
        }
    }
    let served = s.input.tile.props.iter().any(|p| {
        matches!(p.kind, PropKind::BusShelter)
            && Vec2::new(p.pos[0], p.pos[1]).distance(at.truncate()) < 18.0
    });
    if stop.boardings >= 60.0 && !served {
        let q = at.truncate() + behind * 5.0 + side * 1.7;
        if dry(s, q) {
            let p = q.extend(s.ground(q, at.z));
            let face = -side;
            shelter(s, p, face.y.atan2(face.x));
        }
    }
}

/// Orders an interval that reaches from `a` to `b` on one side.
fn span(side: f32, a: f32, b: f32) -> (f32, f32) {
    if side > 0.0 { (a, b) } else { (-b, -a) }
}

/// "The Ride" sign: maroon panel, and the stop's number on a white strip
/// against the pole.
fn the_ride(b: &mut Builder, p: &Palette, f: &Frame, side: f32, stop: &Stop) {
    let (u0, u1) = span(side, 0.035, 0.4);
    b.rect(p.sheeted(WHITE), f, u0, u1, 0.0, 0.5, 0.0);
    let (r0, r1) = span(side, 0.105, 0.39);
    b.rect(p.sheeted(MAROON), f, r0, r1, 0.012, 0.488, 0.003);
    let vertical = |u: f32, v: f32| Frame {
        o: f.at(u, v, 0.005),
        r: f.up,
        up: -f.r,
        n: f.n,
    };
    let t = Text::new(Font::Sans, 0.075, WHITE);
    p.label_within(b, &vertical(r0 + 0.095, 0.03), "The Ride", &t, 0.43);
    // Bus, and the routes on blue stickers.
    let c = r1 - 0.075;
    bus(b, p, &f.moved(c, 0.385, 0.005), 0.1);
    let t = Text::new(Font::Sans, 0.034, WHITE).align(Align::Center);
    for (i, call) in stop.routes.iter().take(5).enumerate() {
        let v = 0.31 - i as f32 * 0.05;
        b.rect(
            p.sheeted(ROUTE_BLUE),
            f,
            c - 0.058,
            c + 0.058,
            v,
            v + 0.045,
            0.006,
        );
        p.label_within(b, &f.moved(c, v + 0.01, 0.007), &call.route, &t, 0.1);
    }
    let strip = if side > 0.0 { 0.085 } else { -0.055 };
    let t = Text::new(Font::Sans, 0.036, BLACK);
    p.label(b, &vertical(strip, 0.24), &stop.id, &t);
}

/// "My Stop" sign, with the number in a white box.
fn my_stop(b: &mut Builder, p: &Palette, f: &Frame, side: f32, stop: &Stop) {
    let (u0, u1) = span(side, 0.04, 0.34);
    b.rect(p.sheeted(WHITE), f, u0, u1, 0.0, 0.48, 0.0);
    b.rect(
        p.sheeted(MAROON),
        f,
        u0 + 0.01,
        u1 - 0.01,
        0.01,
        0.47,
        0.003,
    );
    let t = Text::new(Font::Sans, 0.05, WHITE);
    p.label(b, &f.moved(u0 + 0.02, 0.41, 0.005), "MY", &t);
    b.rect(
        p.sheeted(WHITE),
        f,
        u0 + 0.12,
        u1 - 0.02,
        0.405,
        0.455,
        0.005,
    );
    let n = Text::new(Font::Sans, 0.036, BLACK).align(Align::Center);
    let mid = (u0 + 0.12 + u1 - 0.02) / 2.0;
    p.label_within(b, &f.moved(mid, 0.417, 0.007), &stop.id, &n, 0.14);
    let vertical = Frame {
        o: f.at(u0 + 0.03, 0.39, 0.005),
        r: -f.up,
        up: f.r,
        n: f.n,
    };
    let big = Text::new(Font::Sans, 0.085, rgb(0xd8a9b0));
    p.label_within(b, &vertical, "STOP", &big, 0.24);
    bus(b, p, &f.moved(u0 + 0.07, 0.05, 0.005), 0.085);
    p.logo(b, &f.moved(u0 + 0.07, 0.1, 0.006), Logo::Red, 0.022);
    let t = Text::new(Font::Sans, 0.017, WHITE).align(Align::Right);
    p.label(b, &f.moved(u1 - 0.02, 0.05, 0.005), "303.299.6000", &t);
    p.label(b, &f.moved(u1 - 0.02, 0.028, 0.005), "rtd-denver.com", &t);
    let t = Text::new(Font::Sans, 0.032, WHITE).align(Align::Right);
    for (i, call) in stop.routes.iter().take(6).enumerate() {
        let v = 0.355 - i as f32 * 0.044;
        p.label_within(b, &f.moved(u1 - 0.02, v, 0.005), &call.route, &t, 0.13);
    }
}

/// Front of a bus in white, `w` meters wide, standing on the frame's origin.
fn bus(b: &mut Builder, p: &Palette, f: &Frame, w: f32) {
    let u = w / 2.0;
    let white = p.sheeted(WHITE);
    let dark = p.sheeted(MAROON);
    b.rect(white, f, -u, u, 0.012, w, 0.0);
    b.rect(dark, f, -u * 0.82, u * 0.82, w * 0.45, w * 0.88, 0.002);
    b.rect(dark, f, -u * 0.7, -u * 0.3, w * 0.24, w * 0.32, 0.002);
    b.rect(dark, f, u * 0.3, u * 0.7, w * 0.24, w * 0.32, 0.002);
    for k in [-0.7f32, 0.45] {
        b.rect(white, f, u * k, u * (k + 0.25), 0.0, 0.012, 0.0);
    }
}

/// Black gate panel on a square post.
fn gate_sign(
    near: &mut Builder,
    far: &mut Builder,
    p: &Palette,
    o: Vec3,
    heading: f32,
    gate: &str,
    stop: &Stop,
) {
    let black = p.painted(BLACK);
    near.cuboid(
        galvanized(),
        o - Vec3::new(0.026, 0.026, 0.0),
        o + Vec3::new(0.026, 0.026, 0.5),
    );
    for b in [&mut *near, &mut *far] {
        b.cuboid(
            black,
            o + Vec3::new(-0.03, -0.03, 0.45),
            o + Vec3::new(0.03, 0.03, 3.3),
        );
    }
    let f = Frame::facing(o + Vec3::Z * 2.3, heading);
    let (w, h) = (0.44, 0.98);
    for (f, side) in [(f, 1.0f32), (f.flipped(), -1.0)] {
        let (u0, u1) = span(side, 0.05, 0.05 + w);
        let mid = (u0 + u1) / 2.0;
        for b in [&mut *near, &mut *far] {
            b.rect(p.sheeted(rgb(0x8d9294)), &f, u0, u1, 0.0, h, 0.012);
            b.rect(black, &f, u0 + 0.01, u1 - 0.01, 0.01, h - 0.01, 0.014);
        }
        let c = f.moved(mid, 0.0, 0.016);
        let t = Text::new(Font::Sans, 0.07, WHITE).align(Align::Center);
        p.label(near, &c.moved(0.0, h - 0.12, 0.0), "GATE", &t);
        let size = if gate.len() > 1 { 0.21 } else { 0.32 };
        let big = Text::new(Font::Sans, size, WHITE).align(Align::Center);
        for b in [&mut *near, &mut *far] {
            p.label_within(b, &c.moved(0.0, h - 0.17 - size, 0.0), gate, &big, w - 0.06);
        }
        near.rect(p.sheeted(WHITE), &c, -0.18, 0.18, h - 0.525, h - 0.52, 0.0);
        let bold = Text::new(Font::Sans, 0.06, WHITE).align(Align::Center);
        let small = Text::new(Font::Sans, 0.032, WHITE).align(Align::Center);
        let mut v = h - 0.6;
        for call in stop.routes.iter().take(3) {
            p.label_within(near, &c.moved(0.0, v, 0.0), &call.route, &bold, w - 0.08);
            let place = title(&call.headsign);
            p.label_within(near, &c.moved(0.0, v - 0.05, 0.0), &place, &small, w - 0.06);
            v -= 0.125;
        }
        p.logo(near, &c.moved(0.13, 0.055, 0.0), Logo::Red, 0.045);
    }
}

/// Headsign in title case.
pub(super) fn title(s: &str) -> String {
    let keep = s.chars().any(char::is_lowercase);
    if keep {
        return s.to_owned();
    }
    s.split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            let first = c.next().unwrap_or(' ');
            format!("{first}{}", c.as_str().to_lowercase())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A shelter that faces `heading`, in the style of the neighborhood.
pub(super) fn shelter(s: &mut Site, at: Vec3, heading: f32) {
    let q = at.truncate();
    let ad = Rng::at(q.x, q.y).below(4) as u8;
    let signs = |reach: f32| {
        let props = &s.input.tile.props;
        props.iter().filter_map(move |p| match &p.kind {
            PropKind::BusStopSign { stop } if Vec2::new(p.pos[0], p.pos[1]).distance(q) < reach => {
                Some(stop)
            }
            _ => None,
        })
    };
    let highway = signs(9.0)
        .filter_map(|id| s.service.stop(id))
        .any(|stop| stop.name.starts_with("US 36"));
    let item = match district(q) {
        _ if highway => {
            // One canopy serves the gates beside one another.
            let near = |p: &Vec3| p.truncate().distance(q) < 21.0;
            if s.canopies.iter().any(near) {
                return;
            }
            s.canopies.push(at);
            Item::ShelterMaroon
        }
        District::BoulderCore | District::Campus => Item::ShelterBlue,
        District::Downtown | District::UnionStation | District::LoDo => Item::ShelterGlass(ad),
        _ if q.y > 12_000.0 && q.x < -12_000.0 => Item::ShelterBlue,
        _ if (q.y + 1450.0).abs() < 60.0 && (-6400.0..-2200.0).contains(&q.x) => {
            Item::ShelterOrange
        }
        _ => {
            let arterial = s
                .streets
                .nearest(q, 20.0, |_| true)
                .is_some_and(|r| r.class <= RoadClass::Tertiary);
            Item::ShelterVault(arterial.then_some(ad))
        }
    };
    place(s, item, at, heading, 2.6);
}

/// Shelters which maps and scans show as small buildings.
pub(super) fn mapped(s: &mut Site) {
    let tile = s.input.tile;
    for b in &tile.buildings {
        let Some(super::Mapped {
            center: c,
            axis,
            half,
            z,
        }) = super::shelter(tile, b)
        else {
            continue;
        };
        let known = tile.props.iter().any(|p| {
            matches!(p.kind, PropKind::BusShelter)
                && Vec2::new(p.pos[0], p.pos[1]).distance(c) < 14.0
        });
        if known {
            continue;
        }
        let mut n = axis.perp();
        if let Some(h) = s.streets.front(c, 40.0) {
            n *= (h.point - c).dot(n).signum();
        }
        let at = c.extend(s.ground(c, z));
        let heading = n.y.atan2(n.x);
        if half.x > 3.6 {
            let ad = Rng::at(c.x, c.y).below(4) as u8;
            place(s, Item::ShelterLong(ad), at, heading, 5.6);
        } else {
            shelter(s, at, heading);
        }
    }
}

/// A shelter with a trash can `beside` its middle.
fn place(s: &mut Site, item: Item, at: Vec3, heading: f32, beside: f32) {
    let i = s.add(item, at, heading);
    s.out.lamps.push(i);
    let f = Frame::facing(at, heading);
    let can = f.at(-beside, 0.0, 0.1);
    let g = can.truncate();
    s.add(Item::TrashCan, g.extend(s.ground(g, at.z)), heading);
}
