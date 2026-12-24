//! Curbside bus stops and lettered gates.

use glam::{Vec2, Vec3};
use rtd_core::world::{PropKind, RoadClass};

use super::{Call, Stop};
use crate::buildings::district::{District, district};
use crate::kit::{Builder, Color, Frame, Rng, WHITE, rgb};
use crate::palette::{Align, Font, Logo, Palette, Text};
use crate::props::{Item, Site, face, galvanized, rounded};

const MAROON: Color = rgb(0x9a1b33);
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
    let top = o + Vec3::Z * h;
    s.near.tube(galvanized(), o, top, 0.028, 0.028, 8, false);
    s.near.tube(
        pal.painted(BLACK),
        top - Vec3::Z * 0.03,
        top + Vec3::Z * 0.025,
        0.031,
        0.03,
        8,
        true,
    );
    s.far.tube(galvanized(), o, top, 0.035, 0.035, 4, false);
    let f = Frame::facing(top, heading);
    let toward = s
        .streets
        .nearest(at.truncate(), 20.0, |_| true)
        .map_or(-1.0, |r| {
            let d = (r.point - at.truncate()).extend(0.0);
            if d.dot(f.r) < 0.0 { -1.0 } else { 1.0 }
        });
    let many = stop.routes.len() > 4;
    let center = matches!(
        district(at.truncate()),
        District::Downtown | District::LoDo | District::UnionStation
    );
    let older = many || r.chance(0.45);
    if center && stop.routes.len() > 2 {
        let [w, tall] = DOWNTOWN;
        let f = f.moved(0.0, -tall - 0.02, 0.034);
        downtown(&mut s.near, pal, &f, stop);
        let back = f.moved(0.0, 0.0, -0.003).flipped();
        for b in [&mut s.near, &mut s.far] {
            b.panel(pal.steel, &back, [-w / 2.0, 0.0, w / 2.0, tall], 0.0);
        }
        let r = [-w / 2.0, 0.0, w / 2.0, tall];
        s.far.panel(pal.sheeted(rgb(0xb3a9a6)), &f, r, 0.0);
    } else {
        // The flag hangs over the curb.
        let (tall, reach) = if many {
            (list_height(stop), PLATE[0] + LIST)
        } else {
            (HEIGHT, PLATE[1])
        };
        let f = f.moved(0.0, -tall - 0.07, 0.0);
        let at = if many {
            [tall * 0.2, tall * 0.8]
        } else {
            BOLTS
        };
        straps(&mut s.near, &f, toward, at);
        for (f, side) in [(f, toward), (f.flipped(), -toward)] {
            let f = f.moved(0.0, 0.0, 0.005);
            let color = if many { BLACK } else { MAROON };
            if many {
                list(&mut s.near, pal, &f, side, stop);
            } else if older {
                the_ride(&mut s.near, pal, &f, side, stop);
            } else {
                my_stop(&mut s.near, pal, &f, side, stop);
            }
            let (u0, u1) = span(side, PLATE[0], reach);
            s.far.rect(pal.sheeted(color), &f, u0, u1, 0.0, tall, 0.0);
        }
    }

    // Busy stops without a shelter get a bench and a can.
    let behind = Vec2::from_angle(heading);
    let road = (-toward) * 1.0;
    let side = f.r.truncate() * road;
    let bench = at.truncate() + behind * 2.6 + side * 0.9;
    let dry = |s: &Site, p: Vec2| s.streets.clearance(p, 4.0) > 0.7 && !super::union::doorway(p);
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

/// Outline of a plate that reaches from `a` to `b` on one side of the pole and
/// has round corners away from the pole.
fn flag(side: f32, a: f32, b: f32, v: [f32; 2], corner: f32) -> Vec<Vec2> {
    let (u0, u1) = span(side, a, b);
    let c = if side > 0.0 {
        [0.0, corner, corner, 0.0]
    } else {
        [corner, 0.0, 0.0, corner]
    };
    rounded([u0, v[0], u1, v[1]], c)
}

/// Straps around the pole that hold a plate at the heights `at`.
fn straps(b: &mut Builder, f: &Frame, side: f32, at: [f32; 2]) {
    for v in at {
        let c = f.at(0.0, v, 0.0);
        b.tube(
            galvanized(),
            c - Vec3::Z * 0.011,
            c + Vec3::Z * 0.011,
            0.0325,
            0.0325,
            8,
            false,
        );
        let (u0, u1) = span(side, 0.03, 0.078);
        b.bar(
            galvanized(),
            f,
            u0,
            u1,
            v - 0.011,
            v + 0.011,
            -0.004,
            0.004,
            0,
        );
    }
}

fn bolts(b: &mut Builder, p: &Palette, f: &Frame, side: f32, at: [f32; 2]) {
    for v in at {
        let c = f.at(0.064 * side, v, 0.0);
        b.tube(p.steel, c, c + f.n * 0.007, 0.008, 0.007, 6, true);
    }
}

/// Plate heights of the bolts on both of the common signs.
const BOLTS: [f32; 2] = [0.115, 0.34];
/// Plate edges, measured from the pole.
const PLATE: [f32; 2] = [0.042, 0.347];
const HEIGHT: f32 = 0.457;

/// Reads upward from `(u, v)`.
fn upward(f: &Frame, u: f32, v: f32) -> Frame {
    Frame {
        o: f.at(u, v, 0.0),
        r: f.up,
        up: -f.r,
        n: f.n,
    }
}

/// Reads downward from `(u, v)`.
fn downward(f: &Frame, u: f32, v: f32) -> Frame {
    Frame {
        o: f.at(u, v, 0.0),
        r: -f.up,
        up: f.r,
        n: f.n,
    }
}

/// Name as painted on signs, e.g., `Dash`.
fn painted(route: &str) -> String {
    match route {
        "BOLT" | "DASH" | "HOP" | "JUMP" | "SKIP" => title(route),
        _ => route.to_owned(),
    }
}

/// Decal `w` meters wide and `h` tall, centered over the frame's origin: the
/// route in the color of the service, and the places in small print.
fn decal(b: &mut Builder, p: &Palette, f: &Frame, w: f32, h: f32, call: &Call) {
    let color = match call.color {
        [0x00, 0x76, 0xce] => ROUTE_BLUE,
        // Airport routes.
        [0x57, 0xc1, 0xe9] => rgb(0x1f4488),
        [r, g, b] => rgb(u32::from_be_bytes([0, r, g, b])),
    };
    b.panel(p.sheeted(WHITE), f, [-w / 2.0, 0.0, w / 2.0, h], 0.0);
    let e = h * 0.04;
    b.panel(
        p.sheeted(color),
        f,
        [-w / 2.0 + e, e, w / 2.0 - e, h - e],
        0.001,
    );
    let t = Text::new(Font::Sans, h * 0.4, WHITE);
    let name = painted(&call.route);
    p.label_within(b, &f.moved(0.0, h * 0.52, -0.003), &name, &t, w * 0.92);
    let t = Text::new(Font::Sans, h * 0.13, WHITE);
    let rows = halves(&call.places);
    for (row, v) in rows.iter().zip([0.31, 0.11]) {
        p.label_within(b, &f.moved(0.0, h * v, -0.003), row, &t, w * 0.92);
    }
}

/// Splits a route's places at the space or slash closest to the middle.
fn halves(s: &str) -> [&str; 2] {
    let mid = s.len() / 2;
    let cut = s
        .char_indices()
        .filter(|c| c.1 == ' ')
        .map(|c| c.0)
        .min_by_key(|i| i.abs_diff(mid))
        .filter(|_| s.len() > 16);
    match cut {
        Some(i) => [&s[..i], &s[i + 1..]],
        None => [s, ""],
    }
}

/// "The Ride": an aluminum plate with a maroon panel, and the stop's number
/// along the pole.
fn the_ride(b: &mut Builder, p: &Palette, f: &Frame, side: f32, stop: &Stop) {
    let [near, far] = PLATE;
    let outline = flag(side, near, far, [0.0, HEIGHT], 0.036);
    face(b, p.sheeted(rgb(0xd9d6cf)), f, &outline);
    let (r0, r1) = span(side, near + 0.066, far - 0.007);
    let panel = rounded([r0, 0.008, r1, HEIGHT - 0.008], [0.03; 4]);
    face(b, p.sheeted(MAROON), &f.moved(0.0, 0.0, 0.001), &panel);
    let t = Text::new(Font::Sans, 0.062, WHITE).align(Align::Left);
    let print = f.moved(0.0, 0.0, -0.003);
    p.label_within(b, &upward(&print, r0 + 0.081, 0.018), "The Ride", &t, 0.42);
    let c = r1 - 0.071;
    bus(b, p, &f.moved(c, 0.317, 0.002), 0.1, false);
    // Decals shrink when a stop has many.
    let routes = &stop.routes[..stop.routes.len().min(6)];
    let step = (0.3 / routes.len().max(1) as f32).min(0.054);
    for (i, call) in routes.iter().enumerate() {
        let v = 0.314 - (i + 1) as f32 * step;
        decal(b, p, &f.moved(c, v, 0.003), 0.118, step - 0.004, call);
    }
    let u = 0.075 * side;
    b.panel(
        p.sheeted(WHITE),
        f,
        [u - 0.019, 0.142, u + 0.019, 0.305],
        0.002,
    );
    let t = Text::new(Font::Sans, 0.027, BLACK);
    p.label_within(b, &downward(&print, u - 0.0135, 0.2235), &stop.id, &t, 0.14);
    bolts(b, p, f, side, BOLTS);
}

/// "My Stop", with the number in a white box and without routes.
fn my_stop(b: &mut Builder, p: &Palette, f: &Frame, side: f32, stop: &Stop) {
    let [near, far] = PLATE;
    let outline = flag(side, near, far, [0.0, HEIGHT], 0.036);
    face(b, p.sheeted(WHITE), f, &outline);
    let (r0, r1) = span(side, near + 0.036, far - 0.008);
    let panel = rounded([r0, 0.009, r1, HEIGHT - 0.009], [0.03; 4]);
    face(b, p.sheeted(MAROON), &f.moved(0.0, 0.0, 0.001), &panel);
    let print = f.moved(0.0, 0.0, -0.003);
    let t = Text::new(Font::Sans, 0.052, WHITE).align(Align::Left);
    p.label_within(b, &print.moved(r0 + 0.018, 0.372, 0.0), "MY", &t, 0.074);
    b.panel(
        p.sheeted(WHITE),
        f,
        [r1 - 0.142, 0.374, r1 - 0.018, 0.422],
        0.002,
    );
    let n = Text::new(Font::Sans, 0.031, BLACK);
    p.label_within(b, &print.moved(r1 - 0.08, 0.383, 0.0), &stop.id, &n, 0.112);
    let big = Text::new(Font::Sans, 0.07, WHITE).align(Align::Left);
    p.label_within(b, &downward(&print, r0 + 0.02, 0.362), "STOP", &big, 0.222);
    bus(b, p, &f.moved(r0 + 0.055, 0.03, 0.002), 0.074, true);
    let small = Text::new(Font::Sans, 0.011, WHITE).align(Align::Right);
    let large = Text::new(Font::Sans, 0.0155, WHITE).align(Align::Right);
    for (row, v, t) in [
        ("For next arrival call:", 0.066, small),
        ("303.299.6000", 0.045, large),
        ("RTD-Denver.com", 0.026, large),
    ] {
        p.label_within(b, &print.moved(r1 - 0.017, v, 0.0), row, &t, 0.125);
    }
    bolts(b, p, f, side, BOLTS);
}

/// Width of the list that stands in for "The Ride" where many routes call.
const LIST: f32 = 0.36;

fn list_height(stop: &Stop) -> f32 {
    0.15 + 0.078 * stop.routes.len().min(11) as f32
}

/// "ROUTES": white names on black, from top to bottom.
fn list(b: &mut Builder, p: &Palette, f: &Frame, side: f32, stop: &Stop) {
    let h = list_height(stop);
    let [near, _] = PLATE;
    let outline = flag(side, near, near + LIST, [0.0, h], 0.03);
    face(b, p.sheeted(rgb(0xb9bdbf)), f, &outline);
    let (r0, r1) = span(side, near + 0.012, near + LIST - 0.012);
    b.panel(p.sheeted(BLACK), f, [r0, 0.012, r1, h - 0.05], 0.001);
    p.logo(b, &f.moved(r1 - 0.05, h - 0.028, -0.003), Logo::Red, 0.026);
    let print = f.moved((r0 + r1) / 2.0, 0.0, -0.003);
    let t = Text::new(Font::Sans, 0.044, WHITE);
    p.label_within(b, &print.moved(0.0, h - 0.108, 0.0), "ROUTES", &t, 0.29);
    let name = Text::new(Font::Sans, 0.029, WHITE);
    let small = Text::new(Font::Sans, 0.0135, WHITE);
    for (i, call) in stop.routes.iter().take(11).enumerate() {
        let v = h - 0.12 - i as f32 * 0.078;
        b.panel(p.sheeted(WHITE), f, [r0, v - 0.001, r1, v + 0.001], 0.002);
        p.label_within(
            b,
            &print.moved(0.0, v - 0.036, 0.0),
            &call.route,
            &name,
            0.3,
        );
        for (row, d) in halves(&call.places).iter().zip([0.053, 0.0705]) {
            p.label_within(b, &print.moved(0.0, v - d, 0.0), row, &small, 0.3);
        }
    }
    b.panel(p.sheeted(WHITE), f, [r1 - 0.12, 0.002, r1, 0.03], 0.003);
    let n = Text::new(Font::Sans, 0.019, BLACK);
    let at = f.moved(r1 - 0.06, 0.0065, -0.002);
    p.label_within(b, &at, &stop.id, &n, 0.1);
}

/// Size of downtown Denver's signs.
const DOWNTOWN: [f32; 2] = [0.46, 0.92];

/// Downtown Denver's sign, centered on the pole: the stop's name, the routes,
/// and where the first of several buses pulls up.
fn downtown(b: &mut Builder, p: &Palette, f: &Frame, stop: &Stop) {
    let [w, h] = DOWNTOWN;
    let u = w / 2.0;
    face(
        b,
        p.sheeted(rgb(0xd9d6cf)),
        f,
        &rounded([-u, 0.0, u, h], [0.03; 4]),
    );
    let print = f.moved(0.0, 0.0, -0.003);
    let t = Text::new(Font::Sans, 0.036, BLACK);
    let name = stop.name.to_uppercase();
    let name = name.replace(" ST ", " ").replace(" AVE ", " ");
    let rows = halves(&name);
    let first = if rows[1].is_empty() { 0.83 } else { 0.855 };
    for (row, v) in rows.iter().zip([first, 0.81]) {
        p.label_within(b, &print.moved(0.0, v, 0.0), row, &t, w - 0.07);
    }
    face(
        b,
        p.sheeted(MAROON),
        &f.moved(0.0, 0.0, 0.001),
        &rounded([-u + 0.012, 0.4, -0.012, 0.785], [0.012; 4]),
    );
    let ride = Text::new(Font::Sans, 0.066, WHITE).align(Align::Left);
    p.label_within(
        b,
        &upward(&print, -u + 0.092, 0.415),
        "The Ride",
        &ride,
        0.355,
    );
    bus(b, p, &f.moved(-0.068, 0.6, 0.002), 0.092, false);
    if stop.routes.len() >= 5 {
        let r = [-u + 0.012, 0.245, -0.012, 0.392];
        b.panel(p.sheeted(BLACK), f, r, 0.001);
        let e = 0.0025;
        b.panel(
            p.sheeted(WHITE),
            f,
            [r[0] + e, r[1] + e, r[2] - e, r[3] - e],
            0.002,
        );
        let t = Text::new(Font::Sans, 0.0185, BLACK);
        let rows = ["FIRST BUS", "PULL FORWARD", "40 FEET BEYOND", "THIS SIGN"];
        for (i, row) in rows.iter().enumerate() {
            let at = print.moved((r[0] + r[2]) / 2.0, 0.358 - i as f32 * 0.034, 0.0);
            p.label_within(b, &at, row, &t, 0.185);
        }
    }
    let routes = &stop.routes[..stop.routes.len().min(12)];
    let step = (0.72 / routes.len().max(1) as f32).min(0.062);
    for (i, call) in routes.iter().enumerate() {
        let v = 0.785 - (i + 1) as f32 * step;
        decal(
            b,
            p,
            &f.moved(u / 2.0 + 0.004, v, 0.002),
            0.185,
            step - 0.006,
            call,
        );
    }
    p.logo(b, &f.moved(-u + 0.055, 0.03, -0.003), Logo::Red, 0.03);
    let t = Text::new(Font::Sans, 0.023, BLACK).align(Align::Right);
    p.label(b, &print.moved(u - 0.02, 0.018, 0.0), "303.299.6000", &t);
}

/// Front of a bus in white, `w` meters wide, standing on the frame's origin.
/// RTD's logo can take the place of the windshield.
fn bus(b: &mut Builder, p: &Palette, f: &Frame, w: f32, logo: bool) {
    let u = w / 2.0;
    let (white, dark) = (p.sheeted(WHITE), p.sheeted(MAROON));
    let body = rounded(
        [-u, w * 0.14, u, w * 1.27],
        [w * 0.05, w * 0.05, w * 0.1, w * 0.1],
    );
    face(b, white, f, &body);
    for k in [-0.72f32, 0.44] {
        b.panel(white, f, [u * k, 0.0, u * (k + 0.28), w * 0.15], 0.0);
    }
    let shield = [-u * 0.86, w * 0.5, u * 0.86, w * 1.05];
    b.panel(dark, f, shield, 0.001);
    if logo {
        p.logo(b, &f.moved(0.0, w * 0.78, -0.004), Logo::White, w * 0.36);
    } else {
        b.panel(dark, f, [-u * 0.7, w * 1.12, u * 0.7, w * 1.18], 0.001);
        b.panel(
            white,
            f,
            [-w * 0.012, shield[1], w * 0.012, shield[3]],
            0.002,
        );
        b.panel(white, f, [-u * 0.86, w * 0.58, u * 0.86, w * 0.6], 0.002);
    }
    b.panel(dark, f, [-u * 0.86, w * 0.28, u * 0.86, w * 0.42], 0.001);
    for k in [-0.68f32, -0.4, 0.4, 0.68] {
        let c = f.at(u * k, w * 0.35, 0.002);
        b.disc(white, c, f.n, w * 0.05, 8);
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
