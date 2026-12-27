//! Operator turn signs, which RTD calls Trailblazer signs: small plates that
//! show bus operators where a route turns.

use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use rtd_core::world::PropKind;
use rtd_core::{assets, geo};
use serde::Deserialize;

use super::Site;
use super::items::{BLACK, face, plate, post, regulatory, rounded};
use crate::kit::{Builder, Color, Frame, WHITE, rgb};
use crate::palette::{Align, Font, Ink, Palette, Text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    Left,
    Straight,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ground {
    #[default]
    Green,
    /// A left turn, mostly after the last stop before it.
    Red,
    /// A detour.
    Orange,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// The text and the arrow share a row.
    #[default]
    Row,
    ArrowFirst,
    TextFirst,
}

/// One arrow, and the text that belongs to the arrow.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Panel {
    pub turn: Turn,
    /// Rows as painted, e.g., `225 & L`.  Without any, the panel shows the
    /// arrow alone.
    #[serde(default)]
    pub text: Vec<String>,
    #[serde(default)]
    pub layout: Layout,
}

/// A piece of metal with one panel, or with several from top to bottom.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Plate {
    #[serde(default)]
    pub ground: Ground,
    pub panels: Vec<Panel>,
}

/// Plates on one post, from top to bottom, or from left to right.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TurnSign {
    pub plates: Vec<Plate>,
    #[serde(default)]
    pub abreast: bool,
}

/// What hangs above a turn sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Above {
    /// The sign of a bus stop.
    BusStop,
    StopSign,
    SpeedLimit,
    /// "Right lane must turn right."
    RightLane,
    /// "Curbed lane, bicycles only."
    CurbedLane,
    /// Two signs for the other direction, seen from the back.
    Backs,
}

#[derive(Default, Deserialize)]
struct Posts {
    sign: Vec<Post>,
}

#[derive(Deserialize)]
struct Post {
    /// Bus stop whose pole holds the sign.
    stop: Option<String>,
    /// Latitude and longitude of another post.
    post: Option<[f64; 2]>,
    above: Option<Above>,
    /// Compass heading of the bus.
    approach: Option<f32>,
    #[serde(flatten)]
    sign: TurnSign,
}

fn posts() -> &'static [Post] {
    static POSTS: OnceLock<Posts> = OnceLock::new();
    &POSTS
        .get_or_init(|| assets::load("service/operator_signs.toml").unwrap_or_default())
        .sign
}

/// Hangs the signs of a tile.
pub(super) fn build(s: &mut Site) {
    for post in posts() {
        let Some((foot, heading, above, new)) = place(s, post) else {
            continue;
        };
        let foot = s.local(foot);
        let pal = &s.lib.palette;
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            if new {
                traffic_sign(b, pal, foot, heading, above, fine);
            }
            turn_sign(b, pal, foot, heading, above, &post.sign, fine);
        }
    }
}

/// Foot and heading of the post, what hangs there, and whether the map lacks
/// the post.
fn place(s: &Site, post: &Post) -> Option<(Vec3, f32, Above, bool)> {
    let props = &s.input.tile.props;
    if let Some(id) = &post.stop {
        if s.service.stop(id).is_none_or(|t| t.gate.is_some()) {
            return None;
        }
        let pole = props
            .iter()
            .find(|p| matches!(&p.kind, PropKind::BusStopSign { stop } if stop == id))?;
        let foot = s.clear(pole.pos, 0.0);
        return Some((foot, pole.heading, Above::BusStop, false));
    }
    let [lat, lon] = post.post?;
    let above = post.above?;
    let q = geo::project(lat, lon).as_vec2();
    let corner = s.input.tile.id.origin().as_vec2();
    let inside = (q - corner).cmpge(Vec2::ZERO).all()
        && (q - corner).cmplt(Vec2::splat(geo::TILE_SIZE as f32)).all();
    if !inside {
        return None;
    }
    let (east, north) = post.approach?.to_radians().sin_cos();
    let ahead = Vec2::new(east, north);
    let known = |k: &PropKind| match above {
        Above::StopSign => *k == PropKind::StopSign,
        Above::SpeedLimit => matches!(k, PropKind::SpeedLimit { .. }),
        _ => false,
    };
    let away = |p: &[f32; 3]| Vec2::new(p[0], p[1]).distance(q);
    let found = props
        .iter()
        .filter(|p| known(&p.kind) && away(&p.pos) < 8.0)
        .filter(|p| Vec2::from_angle(p.heading).dot(ahead) < -0.5)
        .min_by(|a, b| away(&a.pos).total_cmp(&away(&b.pos)));
    if let Some(p) = found {
        return Some((s.beside(p.pos, 0.0)?, p.heading, above, false));
    }
    if above == Above::StopSign {
        return None;
    }
    let z = crate::buildings::terrain(s.input.tile, q);
    let foot = s.beside([q.x, q.y, z], 0.0)?;
    Some((foot, (-north).atan2(-east), above, true))
}

const BOTTOM: f32 = 2.1;

/// Ordinary sign which shares the post with a turn sign.
fn traffic_sign(b: &mut Builder, p: &Palette, foot: Vec3, heading: f32, above: Above, fine: bool) {
    let mut own = Builder::new();
    post(&mut own, 2.95, fine);
    b.merge(&own, glam::Affine3A::from_translation(foot));
    let f = Frame::facing(foot + Vec3::Z * BOTTOM, heading).moved(0.0, 0.0, 0.036);
    let words = |b: &mut Builder, rows: &[(f32, f32, &str)], c: Color, max: f32| {
        for &(v, size, row) in rows.iter().filter(|_| fine) {
            let t = Text::new(Font::Highway, size, c).align(Align::Center);
            p.label_within(b, &f.moved(0.0, v, 0.004), row, &t, max);
        }
    };
    match above {
        Above::RightLane => {
            regulatory(b, p, &f, 0.762, 0.762);
            let rows = [
                (0.55, 0.115, "RIGHT LANE"),
                (0.32, 0.14, "MUST"),
                (0.1, 0.115, "TURN RIGHT"),
            ];
            words(b, &rows, BLACK, 0.66);
        }
        Above::SpeedLimit => {
            regulatory(b, p, &f, 0.61, 0.762);
            let rows = [
                (0.6, 0.1, "SPEED"),
                (0.45, 0.1, "LIMIT"),
                (0.08, 0.27, "40"),
            ];
            words(b, &rows, BLACK, 0.5);
        }
        Above::CurbedLane => {
            regulatory(b, p, &f, 0.61, 0.762);
            b.panel(p.sheeted(BLACK), &f, [-0.293, 0.46, 0.293, 0.75], 0.003);
            let at = f.moved(-0.19, 0.605, 0.005);
            let diamond = |k: f32| {
                [[0.0, -0.11], [0.055, 0.0], [0.0, 0.11], [-0.055, 0.0]].map(|q| Vec2::from(q) * k)
            };
            face(b, p.sheeted(WHITE), &at, &diamond(1.0));
            face(
                b,
                p.sheeted(BLACK),
                &at.moved(0.0, 0.0, 0.001),
                &diamond(0.62),
            );
            if fine {
                let t = Text::new(Font::Highway, 0.085, WHITE).align(Align::Center);
                for (v, row) in [(0.63, "CURBED"), (0.5, "LANE")] {
                    p.label_within(b, &f.moved(0.075, v, 0.006), row, &t, 0.36);
                }
                bicycle(b, p, &f.moved(0.0, 0.3, 0.004));
            }
            words(b, &[(0.05, 0.12, "ONLY")], BLACK, 0.4);
        }
        Above::Backs => {
            let back = f.moved(0.0, 0.0, -0.075);
            for (w, v0, v1) in [(0.61, 0.0, 0.762), (0.457, -0.4, -0.02)] {
                let shape = rounded([-w / 2.0, v0, w / 2.0, v1], [0.04; 4]);
                plate(b, p, &back.flipped(), &shape, WHITE);
            }
        }
        Above::BusStop | Above::StopSign => {}
    }
}

/// Symbol about 0.3 m wide, centered on the frame's origin.
fn bicycle(b: &mut Builder, p: &Palette, f: &Frame) {
    let ink = p.sheeted(BLACK);
    let mut stroke = |a: [f32; 2], c: [f32; 2]| {
        let (a, c) = (Vec2::from(a), Vec2::from(c));
        let n = (c - a).normalize_or(Vec2::X).perp() * 0.0045;
        face(b, ink, f, &[a - n, c - n, c + n, a + n]);
    };
    for x in [-0.09f32, 0.09] {
        let rim = |k: usize| {
            let q = Vec2::from_angle(k as f32 * std::f32::consts::TAU / 14.0) * 0.06;
            [x + q.x, q.y - 0.02]
        };
        for k in 0..14 {
            stroke(rim(k), rim(k + 1));
        }
    }
    let (rear, crank, seat, head, front) = (
        [-0.09, -0.02],
        [-0.015, -0.025],
        [-0.045, 0.06],
        [0.065, 0.055],
        [0.09, -0.02],
    );
    for (a, c) in [
        (rear, crank),
        (rear, seat),
        (crank, seat),
        (seat, head),
        (crank, head),
        (head, front),
        (head, [0.055, 0.085]),
        ([0.055, 0.085], [0.09, 0.085]),
        ([-0.07, 0.07], [-0.025, 0.07]),
    ] {
        stroke(a, c);
    }
}

const WIDE: f32 = 0.305;
const NARROW: f32 = 0.229;
const ROW: f32 = 0.165;
const TALL: f32 = 0.457;

/// Height of a panel that shares a plate with others.
fn share(p: &Panel) -> f32 {
    match p.layout {
        Layout::Row => 0.18,
        Layout::ArrowFirst => 0.277,
        Layout::TextFirst => 0.305,
    }
}

fn height(p: &Plate) -> f32 {
    match &p.panels[..] {
        [one] if one.layout == Layout::Row => ROW,
        [_] => TALL,
        many => many.iter().map(share).sum(),
    }
}

/// Fastens a sign to a post that stands on `foot`, below what hangs there.
/// Operators who come from the direction of `heading` read the sign.  A distant
/// model leaves out letters and bolts.
fn turn_sign(
    b: &mut Builder,
    p: &Palette,
    foot: Vec3,
    heading: f32,
    above: Above,
    sign: &TurnSign,
    fine: bool,
) {
    let mut top = match above {
        Above::BusStop => 1.99,
        Above::StopSign => 2.01,
        Above::Backs => BOTTOM + 0.02,
        _ => BOTTOM - 0.02,
    };
    let w = if sign.abreast { NARROW } else { WIDE };
    let mut u = -w * (sign.plates.len() as f32 - 1.0) / 2.0;
    if !sign.abreast {
        u = 0.0;
    }
    for plate in &sign.plates {
        let h = height(plate);
        let f = Frame::facing(foot + Vec3::Z * (top - h), heading).moved(u, 0.0, 0.036);
        // The sun bleaches old plates.
        let age = crate::kit::Rng::at(foot.x + u, foot.y + top).unit();
        draw(b, p, &f, plate, [w, h], age, fine);
        if sign.abreast {
            u += w + 0.004;
        } else {
            top -= h + 0.002;
        }
    }
}

fn draw(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    sign: &Plate,
    [w, h]: [f32; 2],
    age: f32,
    fine: bool,
) {
    let (new, old, ink) = match sign.ground {
        Ground::Green => (0x0b6a47, 0x2b9270, WHITE),
        Ground::Red => (0xb8202a, 0xc94a42, WHITE),
        Ground::Orange => (0xf07818, 0xf09040, BLACK),
    };
    let ground = mix(rgb(new), rgb(old), age * age);
    let border = mix(ground, ink, 0.75);
    let corner = if h > ROW { 0.028 } else { 0.034 };
    let shape = |e: f32| rounded([-w / 2.0 + e, e, w / 2.0 - e, h - e], [corner - e; 4]);
    plate(b, p, f, &shape(0.0), ground);
    if fine {
        // A thin line runs just inside the edge.
        face(
            b,
            p.sheeted(border),
            &f.moved(0.0, 0.0, 0.001),
            &shape(0.004),
        );
        face(
            b,
            p.sheeted(ground),
            &f.moved(0.0, 0.0, 0.002),
            &shape(0.0075),
        );
    }
    let pen = Pen {
        p,
        ink,
        fine,
        f: f.moved(0.0, 0.0, 0.004),
        w,
    };
    let mut v = h;
    for (i, panel) in sign.panels.iter().enumerate() {
        let tall = if sign.panels.len() > 1 {
            share(panel)
        } else {
            h
        };
        v -= tall;
        if i > 0 {
            let line = [-w / 2.0, v + tall - 0.003, w / 2.0, v + tall + 0.003];
            b.panel(p.sheeted(border), &pen.f, line, 0.0);
        }
        pen.panel(b, panel, v, tall);
    }
    if fine {
        for v in [0.02, h - 0.02] {
            let at = pen.f.at(0.0, v, 0.0);
            b.tube(p.steel, at, at + f.n * 0.006, 0.0075, 0.0065, 6, true);
        }
    }
}

fn mix(a: Color, b: Color, k: f32) -> Color {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * k) as u8)
}

struct Pen<'a> {
    p: &'a Palette,
    ink: Color,
    fine: bool,
    f: Frame,
    /// Width of the plate.
    w: f32,
}

impl Pen<'_> {
    /// Fills the plate from `v` to `v + h`.
    fn panel(&self, b: &mut Builder, panel: &Panel, v: f32, h: f32) {
        let n = panel.text.len() as f32;
        // The arrow's half length and half height, for a turn to the side.
        let arrow = |b: &mut Builder, u: f32, v: f32, [x, y]: [f32; 2]| {
            let [x, y] = if panel.turn == Turn::Straight {
                [y, x]
            } else {
                [x, y]
            };
            self.arrow(b, panel.turn, [u - x, v - y, u + x, v + y]);
        };
        let rows = |b: &mut Builder, u: f32, low: f32, high: f32, tallest: f32, max: f32| {
            let step = (high - low) / n;
            let mut size = (step * 0.78).min(tallest);
            if panel.layout != Layout::Row {
                // Tall plates have smaller letters for long words, and small
                // plates have narrower ones.
                let width = |r: &String| self.p.text_width(Font::Narrow, size, r);
                let widest = panel.text.iter().map(width).fold(0.0, f32::max);
                size *= (1.2 * max / widest.max(1e-6)).min(1.0);
            }
            for (i, row) in panel.text.iter().enumerate() {
                let v = high - (i as f32 + 0.5) * step - size * 0.36;
                self.line(b, row, u, v, size, max);
            }
        };
        match panel.layout {
            Layout::Row => {
                let side = if panel.turn == Turn::Left { -1.0 } else { 1.0 };
                let reach = 0.06;
                arrow(
                    b,
                    side * (self.w / 2.0 - reach - 0.01),
                    v + h / 2.0,
                    [reach, 0.066],
                );
                let room = self.w - 2.0 * reach - 0.034;
                let u = -side * (self.w / 2.0 - 0.012 - room / 2.0);
                rows(b, u, v + 0.012, v + h - 0.012, 0.125, room);
            }
            Layout::ArrowFirst => {
                let y = if h > 0.3 { 0.062 } else { 0.054 };
                let mid = v + h
                    - 0.028
                    - if panel.turn == Turn::Straight {
                        y
                    } else {
                        0.066
                    };
                arrow(b, 0.0, mid, [y, 0.056]);
                let high = v + h - 0.16;
                let low = (high - n * 0.115).max(v + 0.012);
                rows(b, 0.0, low, high, 0.09, self.w - 0.03);
            }
            Layout::TextFirst => {
                arrow(b, 0.0, v + 0.1, [0.062, 0.075]);
                let low = v + 0.19;
                rows(b, 0.0, low, v + h - 0.022, 0.078, self.w - 0.035);
            }
        }
    }

    /// Fills `[u0, v0, u1, v1]` with a wedge that has a flat tip and a notched
    /// tail.
    fn arrow(&self, b: &mut Builder, turn: Turn, [u0, v0, u1, v1]: [f32; 4]) {
        const RIGHT: [[f32; 2]; 7] = [
            [0.0, 0.0],
            [1.0, 0.31],
            [1.0, 0.69],
            [0.0, 1.0],
            [0.0, 0.67],
            [0.62, 0.5],
            [0.0, 0.33],
        ];
        let mut shape = RIGHT.map(|[x, y]| {
            let [x, y] = match turn {
                Turn::Right => [x, y],
                Turn::Left => [1.0 - x, y],
                Turn::Straight => [y, x],
            };
            Vec2::new(u0 + (u1 - u0) * x, v0 + (v1 - v0) * y)
        });
        if turn != Turn::Right {
            shape.reverse();
        }
        face(b, self.p.sheeted(self.ink), &self.f, &shape);
    }

    /// Centers a line on `u`, with the baseline at `v`.
    fn line(&self, b: &mut Builder, s: &str, u: f32, v: f32, size: f32, max: f32) {
        if self.fine {
            let t = Text::new(Font::Narrow, size, self.ink)
                .align(Align::Center)
                .ink(Ink::Reflective);
            // The label stands 6 mm off the frame.
            self.p
                .label_within(b, &self.f.moved(u, v, -0.005), s, &t, max);
        }
    }
}
