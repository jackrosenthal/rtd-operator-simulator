//! Operator turn signs, which RTD calls Trailblazer signs: small plates that
//! show bus operators where a route turns.

use std::sync::OnceLock;

use glam::{Vec2, Vec3};
use rtd_core::world::PropKind;
use rtd_core::{assets, geo};
use serde::Deserialize;

use super::Site;
use super::items::{BLACK, face, plate, rounded};
use crate::kit::{Builder, Color, Frame, WHITE, rgb};
use crate::palette::{Align, Font, Ink, Palette, Text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// Green.
    #[default]
    Route,
    /// Red: a left turn comes before the next stop.
    LastStop,
    /// Orange.
    Detour,
}

/// Routes that turn the same way.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Panel {
    pub turn: Turn,
    /// Names as painted, e.g., `Dash`, `24`, or `ALL`.  Without names, the
    /// panel shows the arrow alone.
    #[serde(default)]
    pub routes: Vec<String>,
    /// When the turn applies, e.g., `A.M.`
    pub when: Option<String>,
}

/// A plate with one panel, or with several from top to bottom.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TurnSign {
    #[serde(default)]
    pub purpose: Purpose,
    pub panels: Vec<Panel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mount {
    /// A bus stop's pole, below the stop's sign.
    Stop,
    /// A traffic sign's post, below the sign.
    Traffic,
}

#[derive(Default, Deserialize)]
struct Posts {
    sign: Vec<Post>,
}

/// Where a sign hangs: on the pole of a bus stop, or on a stop sign's post.
#[derive(Deserialize)]
struct Post {
    stop: Option<String>,
    /// Latitude and longitude.
    stop_sign: Option<[f64; 2]>,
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
    let tile = s.input.tile;
    let at = |p: &[f32; 3]| Vec2::new(p[0], p[1]);
    let corner = tile.id.origin().as_vec2();
    for post in posts() {
        let (found, mount) = if let Some(id) = &post.stop {
            let pole = tile
                .props
                .iter()
                .find(|p| matches!(&p.kind, PropKind::BusStopSign { stop } if stop == id));
            let gate = s.service.stop(id).is_none_or(|t| t.gate.is_some());
            (pole.filter(|_| !gate), Mount::Stop)
        } else if let Some([lat, lon]) = post.stop_sign {
            let q = geo::project(lat, lon).as_vec2();
            let inside = (q - corner).cmpge(Vec2::ZERO).all()
                && (q - corner).cmplt(Vec2::splat(geo::TILE_SIZE as f32)).all();
            if !inside {
                continue;
            }
            let (east, north) = post.approach.unwrap_or(0.0).to_radians().sin_cos();
            let sign = tile
                .props
                .iter()
                .filter(|p| p.kind == PropKind::StopSign && at(&p.pos).distance(q) < 8.0)
                .filter(|p| Vec2::from_angle(p.heading).dot(Vec2::new(east, north)) < -0.5)
                .min_by(|a, b| {
                    let far = |p: &[f32; 3]| at(p).distance(q);
                    far(&a.pos).total_cmp(&far(&b.pos))
                });
            (sign, Mount::Traffic)
        } else {
            continue;
        };
        let Some(prop) = found else { continue };
        let foot = match mount {
            Mount::Stop => Some(s.clear(prop.pos, 0.0)),
            Mount::Traffic => s.beside(prop.pos, 0.0),
        };
        let Some(foot) = foot.map(|p| s.local(p)) else {
            continue;
        };
        let pal = &s.lib.palette;
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            turn_sign(b, pal, foot, prop.heading, mount, &post.sign, fine);
        }
    }
}

/// Fastens a sign to a post that stands on `foot`.  Operators who come from
/// the direction of `heading` read the sign.  A distant model leaves out
/// letters and bolts.
pub fn turn_sign(
    b: &mut Builder,
    p: &Palette,
    foot: Vec3,
    heading: f32,
    mount: Mount,
    sign: &TurnSign,
    fine: bool,
) {
    let [first, rest @ ..] = &sign.panels[..] else {
        return;
    };
    let (ground, ink) = match sign.purpose {
        Purpose::Route => (rgb(0x0d7a41), WHITE),
        Purpose::LastStop => (rgb(0xb5121b), WHITE),
        Purpose::Detour => (rgb(0xf07818), BLACK),
    };
    // Drawings show a detour's text above the arrow, and lists below.
    let tall =
        first.routes.len() > 1 || sign.purpose == Purpose::Detour && !first.routes.is_empty();
    let (w, h, corner) = match (rest, tall) {
        ([], false) => (0.37, 0.205, 0.04),
        ([], true) => (0.305, 0.41, 0.035),
        _ => (0.305, 0.3 * sign.panels.len() as f32, 0.022),
    };
    let top = match mount {
        Mount::Stop if h < 0.3 => 1.52,
        Mount::Stop => 1.9,
        Mount::Traffic => 2.01,
    };
    let f = Frame::facing(foot + Vec3::Z * (top - h), heading).moved(0.0, 0.0, 0.036);
    let shape = |e: f32| rounded([-w / 2.0 + e, e, w / 2.0 - e, h - e], [corner - e; 4]);
    let front = f.moved(0.0, 0.0, 0.002);
    let pen = Pen {
        p,
        ink,
        fine,
        f: f.moved(0.0, 0.0, 0.004),
    };
    if !rest.is_empty() {
        plate(b, p, &f, &shape(0.0), WHITE);
        face(b, p.sheeted(ground), &front, &shape(0.006));
        for (i, panel) in sign.panels.iter().rev().enumerate() {
            let v = i as f32 * 0.3;
            if i > 0 {
                b.panel(
                    p.sheeted(WHITE),
                    &pen.f,
                    [-w / 2.0, v - 0.003, w / 2.0, v + 0.003],
                    0.0,
                );
            }
            pen.arrow(b, panel.turn, [-0.06, v + 0.035, 0.06, v + 0.17]);
            pen.line(b, &title(panel), 0.0, v + 0.205, 0.062, w - 0.04);
        }
    } else if tall {
        plate(b, p, &f, &shape(0.0), ground);
        let names = first.routes.join(", ");
        if sign.purpose == Purpose::Detour {
            pen.line(b, &title(first), 0.0, 0.27, 0.105, w - 0.06);
            pen.arrow(b, first.turn, [-0.085, 0.045, 0.085, 0.225]);
        } else {
            pen.arrow(b, first.turn, [-0.062, 0.25, 0.062, 0.385]);
            let mut rows = wrap(&names, 9);
            rows.extend(first.when.clone());
            let step = (0.215 / rows.len() as f32).min(0.054);
            for (i, row) in rows.iter().enumerate() {
                let v = 0.232 - (i + 1) as f32 * step;
                pen.line(b, row, 0.0, v, step * 0.76, w - 0.04);
            }
        }
    } else {
        plate(b, p, &f, &shape(0.0), ground);
        let side = if first.turn == Turn::Right { 1.0 } else { -1.0 };
        let mid = 0.105 * side;
        pen.arrow(b, first.turn, [mid - 0.074, 0.018, mid + 0.074, h - 0.018]);
        let rows: Vec<&String> = first.routes.iter().chain(&first.when).collect();
        let size = if rows.len() > 1 { 0.07 } else { 0.128 };
        let gap = (h - rows.len() as f32 * size) / (rows.len() + 1) as f32;
        for (i, row) in rows.iter().enumerate() {
            let v = h - (i + 1) as f32 * (size + gap);
            pen.line(b, row, -0.075 * side, v, size, 0.195);
        }
    }
    if fine {
        for v in [0.022, h - 0.022] {
            let at = pen.f.at(0.0, v, 0.0);
            b.tube(p.steel, at, at + f.n * 0.006, 0.0075, 0.0065, 6, true);
        }
    }
}

struct Pen<'a> {
    p: &'a Palette,
    ink: Color,
    fine: bool,
    f: Frame,
}

impl Pen<'_> {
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
            let x = if turn == Turn::Right { x } else { 1.0 - x };
            Vec2::new(u0 + (u1 - u0) * x, v0 + (v1 - v0) * y)
        });
        if turn == Turn::Left {
            shape.reverse();
        }
        face(b, self.p.sheeted(self.ink), &self.f, &shape);
    }

    /// Centers a line on `u`, with the baseline at `v`.
    fn line(&self, b: &mut Builder, s: &str, u: f32, v: f32, size: f32, max: f32) {
        if self.fine {
            let t = Text::new(Font::Sans, size, self.ink)
                .align(Align::Center)
                .ink(Ink::Reflective);
            // The label stands 6 mm off the frame.
            self.p
                .label_within(b, &self.f.moved(u, v, -0.005), s, &t, max);
        }
    }
}

fn title(p: &Panel) -> String {
    let mut s = p.routes.join(", ");
    if let Some(when) = &p.when {
        s = format!("{s} {when}");
    }
    s
}

/// Breaks a list into lines of about `width` letters.
fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        match rows.last_mut() {
            Some(row) if row.len() + word.len() < width => *row = format!("{row} {word}"),
            _ => rows.push(word.to_owned()),
        }
    }
    rows
}
