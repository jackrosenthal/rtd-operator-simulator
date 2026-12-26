//! Canopies of commuter rail platforms, from
//! `assets/service/commuter_canopies.toml`, which explains the fields.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Vec2, Vec3};
use rtd_core::world::RailKind;
use rtd_render::Surface;
use serde::Deserialize;

use super::landing_roof::{fascia, pier, sheet};
use crate::kit::{Builder, Frame, Skin, WHITE, contains, edge_distance, rgb, skip};
use crate::palette::{Lamp, Palette};
use crate::streets::{Streets, Track};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Shape {
    Wing,
    Sail,
    Valley,
    Hip,
    Lantern,
    CrossGable,
    Arch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Base {
    #[default]
    Concrete,
    Brick,
    Trunk,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Canopy {
    shape: Shape,
    size: [f32; 2],
    track: Option<f32>,
    frame: u32,
    roof: Option<u32>,
    lining: Option<u32>,
    mast: Option<u32>,
    screen: Option<u32>,
    #[serde(default)]
    pub post: f32,
    #[serde(default = "low")]
    low: f32,
    rise: f32,
    #[serde(default)]
    masts: f32,
    #[serde(default)]
    leaves: bool,
    #[serde(default)]
    panels: bool,
    #[serde(default)]
    art: bool,
    #[serde(default)]
    base: Base,
    at: Vec<[f64; 2]>,
}

fn low() -> f32 {
    2.9
}

#[derive(Deserialize)]
struct List {
    canopy: Vec<Canopy>,
}

pub(super) fn list() -> Vec<Canopy> {
    let list: List = rtd_core::assets::load("service/commuter_canopies.toml")
        .expect("shipped canopies are valid");
    list.canopy
}

impl Canopy {
    /// Middles of the canopies which stand on a platform.
    pub fn on(&self, streets: &Streets, outline: &[Vec2]) -> impl Iterator<Item = Vec2> {
        let place = |&[lat, lon]: &[f64; 2]| rtd_core::geo::project(lat, lon).as_vec2();
        (self.at.iter())
            .map(move |at| self.beside_track(streets, place(at)))
            .filter(move |p| contains(outline, *p) || edge_distance(outline, *p) < 3.0)
    }

    /// Moves a place across the platform to the right distance from the track.
    fn beside_track(&self, streets: &Streets, p: Vec2) -> Vec2 {
        let mut tracks = streets.tracks(p, 20.0);
        tracks.retain(|t| t.kind == RailKind::CommuterRail);
        let to = |t: &Track| t.point.truncate() - p;
        let Some(near) = tracks.first() else {
            return p;
        };
        if let Some(track) = self.track {
            return p + to(near) - to(near).normalize_or_zero() * track;
        }
        let across = |t: &&Track| to(t).dot(to(near)) < 0.0;
        let other = tracks.iter().find(across);
        other.map_or(p, |t| p + (to(near) + to(t)) / 2.0)
    }

    pub fn half(&self) -> Vec2 {
        Vec2::from(self.size) / 2.0
    }

    /// Whether customers wait below, between posts.
    pub fn shelters(&self) -> bool {
        self.shape != Shape::Arch
    }

    pub fn screen(&self) -> u32 {
        self.screen.unwrap_or(self.frame)
    }

    /// Ends of the wind screens along the line of the posts.
    pub fn bays(&self) -> Vec<[f32; 2]> {
        let u = self.posts();
        let bays = if self.art { vec![0, 1, 2] } else { vec![0, 2] };
        bays.into_iter().map(|i| [u[i], u[i + 1]]).collect()
    }

    fn posts(&self) -> [f32; 4] {
        // The brick piers stand farther out.
        let step = self.size[0] * if self.base == Base::Brick { 0.24 } else { 0.25 };
        [-1.5, -0.5, 0.5, 1.5].map(|i| i * step)
    }

    /// Meters from the middle toward the track, and above the platform.
    pub fn lamp(&self) -> Vec2 {
        let d = self.post + 0.5;
        Vec2::new(d, self.height(d) - 0.14)
    }

    /// Height of the roof's underside, `d` meters from the middle toward the
    /// track.
    fn height(&self, d: f32) -> f32 {
        let half = self.size[1] / 2.0;
        // Of the way from the posts to an edge.
        let arm = if d > self.post {
            (d - self.post) / (half - self.post)
        } else {
            (self.post - d) / (half + self.post)
        };
        let k = match self.shape {
            Shape::Wing if d > self.post => (arm * FRAC_PI_2).sin(),
            Shape::Wing => 0.25 * arm,
            Shape::Sail => (d / half + 1.0) / 2.0,
            Shape::Valley => arm,
            _ => 1.0 - (d / half).abs(),
        };
        self.low + self.rise * k
    }

    /// Draws the canopy on a frame at the middle, which faces the track.
    pub fn draw(&self, b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
        if self.shape == Shape::Arch {
            self.arch(b, p, f, fine);
            return;
        }
        match self.shape {
            Shape::Wing | Shape::Sail | Shape::Valley => self.spread(b, p, f, fine),
            Shape::Lantern => self.lantern(b, p, f, fine),
            _ => self.pitched(b, p, f, fine),
        }
        self.stand(b, p, f, fine);
        let [u0, u1] = [-1.0f32, 1.0].map(|k| k * self.size[0] * 0.3);
        let Vec2 { x: d, y: v } = self.lamp();
        for u in [u0, 0.0, u1] {
            let sides = if fine { 10 } else { 4 };
            b.disc(p.lamp(Lamp::Ceiling), f.at(u, v, d), -f.up, 0.12, sides);
        }
    }

    fn metal(&self, p: &Palette) -> [Skin; 2] {
        let roof = self.roof.unwrap_or(self.frame);
        let under = self.lining.unwrap_or(self.frame);
        let metal = Skin::new(Surface::MetalPanel.into(), rgb(roof));
        [metal, p.painted(rgb(under))]
    }

    /// Roofs which rise toward the edges, on rafters.
    fn spread(&self, b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
        /// Meters from the underside to the panes or the metal.
        const DEEP: f32 = 0.14;
        let [long, half] = self.half().to_array();
        let frame = p.painted(rgb(self.frame));
        let [metal, under] = self.metal(p);
        let section: Vec<f32> = match self.shape {
            Shape::Wing => {
                let n = if fine { 6 } else { 2 };
                let front = (0..=n).map(|i| i as f32 / n as f32);
                let front = front.map(|t| self.post + (half - self.post) * t);
                std::iter::once(-half).chain(front).collect()
            }
            Shape::Sail => vec![-half, half],
            _ => vec![-half, self.post, half],
        };
        // Ends of each roof along the track, and the height above the lower one.
        let roofs = if self.leaves {
            vec![[-long, long * 0.12, 0.0], [-long * 0.12, long, 0.32]]
        } else {
            vec![[-long, long, 0.0]]
        };
        for [u0, u1, lift] in roofs {
            let at = |u: f32, d: f32, v: f32| f.at(u, self.height(d) + lift + v, d);
            for w in section.windows(2) {
                let [x, z] = [w[0], w[1]];
                let q = [(u0, x), (u1, x), (u1, z), (u0, z)].map(|(u, d)| at(u, d, DEEP));
                if self.roof.is_some() {
                    sheet(b, metal, under, q);
                } else {
                    b.quad(p.frosted, q);
                }
            }
            for u in [u0, u1] {
                for w in section.windows(2) {
                    fascia(b, frame, at(u, w[0], 0.16), at(u, w[1], 0.16));
                }
            }
            for d in [-half, half] {
                fascia(b, frame, at(u0, d, 0.16), at(u1, d, 0.16));
            }
            let gap = if !fine {
                4.1
            } else if self.roof.is_some() {
                1.5
            } else {
                1.0
            };
            let n = ((u1 - u0) / gap).round().max(1.0);
            for i in 0..=n as i32 {
                let u = u0 + (u1 - u0) * i as f32 / n;
                let path: Vec<Vec3> = section.iter().map(|&d| at(u, d, 0.06)).collect();
                b.pipe(frame, &path, 0.055, 4);
            }
            for d in [self.post, (self.post + half) / 2.0] {
                b.pipe(frame, &[at(u0, d, 0.0), at(u1, d, 0.0)], 0.07, 4);
            }
        }
        if self.panels {
            let [d0, d1] = [0.1, half - 0.7];
            for w in self.posts().windows(2) {
                let mid = (w[0] + w[1]) / 2.0;
                for v in [DEEP + 0.02, DEEP - 0.08] {
                    let at = |u: f32, d: f32| f.at(u, self.height(d) + v, d);
                    let q = [
                        at(mid - 0.9, d0),
                        at(mid + 0.9, d0),
                        at(mid + 0.9, d1),
                        at(mid - 0.9, d1),
                    ];
                    b.quad(p.frosted, q);
                }
            }
        }
    }

    /// Posts, the beams above, and the masts with rods.
    fn stand(&self, b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
        let half = self.size[1] / 2.0;
        let frame = p.painted(rgb(self.frame));
        let post = p.painted(rgb(self.mast.unwrap_or(self.frame)));
        let sides = if fine { 10 } else { 4 };
        let d = self.post;
        let top = self.height(d);
        let line = self.low.min(top);
        let edges = [0.12 - half, half - 0.12];
        for (i, u) in self.posts().into_iter().enumerate() {
            let head = if self.masts > 0.0 {
                top + 0.14 + self.masts
            } else {
                top
            };
            let from = match self.base {
                Base::Brick if i % 3 == 0 => {
                    pier(b, f, [u, d], 2.5, 0.42);
                    2.5
                }
                Base::Trunk => {
                    let (foot, crown) = (f.at(u, 0.2, d), f.at(u, 2.3, d));
                    let bark = frame.shaded(0.8);
                    b.tube(bark, foot, crown, 0.31, 0.29, sides, true);
                    0.2
                }
                _ => 0.25,
            };
            if from < 1.0 {
                let r = 0.32;
                let stone = Surface::ConcreteWall;
                b.bar(
                    stone,
                    f,
                    u - r,
                    u + r,
                    0.0,
                    0.25,
                    d - r,
                    d + r,
                    skip::BOTTOM,
                );
            }
            let r = 0.13;
            b.bar(
                post,
                f,
                u - r,
                u + r,
                from,
                head,
                d - r,
                d + r,
                skip::BOTTOM,
            );
            for e in edges {
                let reach = (e - d).abs();
                if reach < 0.5 {
                    continue;
                }
                let tip = f.at(u, self.beam(e), e);
                b.pipe(frame, &[f.at(u, self.beam(d), d), tip], 0.07, 4);
                let knee = d + (e - d) * if self.base == Base::Trunk { 0.95 } else { 0.55 };
                let brace = [f.at(u, line - 0.85, d), f.at(u, self.beam(knee), knee)];
                b.pipe(frame, &brace, 0.055, 4);
                if self.masts > 0.0 && fine {
                    let hook = d + (e - d) * 0.92;
                    for k in [-0.9f32, 0.9] {
                        let end = f.at(u + k, self.height(hook) + 0.2, hook);
                        let rod = [f.at(u, head - 0.12, d), end];
                        b.pipe(Skin::new(p.steel, WHITE), &rod, 0.014, 3);
                    }
                }
            }
        }
    }

    /// Height of the cross beams, `d` meters from the middle.
    fn beam(&self, d: f32) -> f32 {
        match self.shape {
            Shape::Wing | Shape::Sail | Shape::Valley => self.height(d) - 0.04,
            _ => self.low - 0.08,
        }
    }

    /// Hipped and gabled roofs, with the eaves at the lowest edge.
    fn pitched(&self, b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
        let [long, half] = self.half().to_array();
        let frame = p.painted(rgb(self.frame));
        let [metal, under] = self.metal(p);
        let (low, high) = (self.low, self.low + self.rise);
        let hip = self.shape == Shape::Hip;
        let ridge = if hip { long - half } else { long };
        for e in [-1.0f32, 1.0] {
            let q = [
                f.at(-long, low, e * half),
                f.at(long, low, e * half),
                f.at(ridge, high, 0.0),
                f.at(-ridge, high, 0.0),
            ];
            sheet(b, metal, under, q);
            fascia(b, frame, q[0], q[1]);
            if fine {
                let n = (long / 0.23).round();
                for i in 1..n as i32 {
                    let u = long * (i as f32 / n * 2.0 - 1.0);
                    let up = ((long - u.abs()) / (long - ridge).max(0.01)).min(1.0);
                    seam(
                        b,
                        metal,
                        f.at(u, low, e * half),
                        f.at(u, low + self.rise * up, e * half * (1.0 - up)),
                    );
                }
            }
            let end = [
                f.at(e * long, low, -half),
                f.at(e * long, low, half),
                f.at(e * ridge, high, 0.0),
            ];
            fascia(b, frame, end[0], end[1]);
            if hip {
                facet(b, metal, under, end);
            } else {
                for side in [end[0], end[1]] {
                    fascia(b, frame, side, end[2]);
                }
                b.pipe(frame, &[(end[0] + end[1]) / 2.0, end[2]], 0.05, 4);
            }
            if self.shape == Shape::CrossGable {
                let wide = 1.65f32.min(half);
                let top = low + self.rise * wide / half;
                let at = |u: f32, v: f32, d: f32| f.at(u, v, e * d);
                let (peak, back) = (at(0.0, top, half + 0.1), at(0.0, top, half - wide));
                for side in [-1.0f32, 1.0] {
                    let foot = at(side * wide, low, half + 0.1);
                    facet(b, metal, under, [foot, peak, back]);
                    fascia(b, frame, foot, peak);
                }
                b.pipe(frame, &[at(-wide, low, half), at(wide, low, half)], 0.07, 4);
            }
        }
        b.pipe(
            metal,
            &[f.at(-ridge, high, 0.0), f.at(ridge, high, 0.0)],
            0.06,
            4,
        );
        self.eaves(b, frame, f, long - 0.3);
    }

    /// Beams along the track, below the roof.
    fn eaves(&self, b: &mut Builder, frame: Skin, f: &Frame, long: f32) {
        let half = self.size[1] / 2.0;
        for d in [-half * 0.7, 0.0, half * 0.7] {
            let v = self.low - 0.02;
            b.pipe(frame, &[f.at(-long, v, d), f.at(long, v, d)], 0.07, 4);
        }
    }

    fn lantern(&self, b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
        /// Half of the raised strip, along and across.
        const GLASS: [f32; 2] = [3.65, 1.0];
        let [long, half] = self.half().to_array();
        let frame = p.painted(rgb(self.frame));
        let [metal, under] = self.metal(p);
        let (low, high) = (self.low, self.low + self.rise);
        let ridge = long - half;
        for e in [-1.0f32, 1.0] {
            let q = [
                f.at(-ridge, low, e * half),
                f.at(ridge, low, e * half),
                f.at(ridge, high, 0.0),
                f.at(-ridge, high, 0.0),
            ];
            sheet(b, metal, under, q);
            gutter(b, frame, f, q[0], q[1]);
            if fine {
                let n = (ridge / 0.23).round();
                for i in 0..=n as i32 {
                    let t = i as f32 / n;
                    seam(b, metal, q[0].lerp(q[1], t), q[3].lerp(q[2], t));
                }
            }
            let n = if fine { 14 } else { 6 };
            let rim = |i: i32| {
                let (sin, cos) = (PI * (i as f32 / n as f32 - 0.5)).sin_cos();
                f.at(e * (ridge + half * cos), low, half * sin)
            };
            let peak = f.at(e * ridge, high, 0.0);
            for i in 0..n {
                let (x, z) = (rim(i), rim(i + 1));
                facet(b, metal, under, [x, z, peak]);
                gutter(b, frame, f, x, z);
                if fine {
                    seam(b, metal, x, peak);
                }
            }
            // The glass leans on the roof, below a cap along the ridge.
            let [u, d] = GLASS;
            let foot = low + self.rise * (1.0 - d / half);
            let pane = [
                f.at(-u, foot + 0.06, e * d),
                f.at(u, foot + 0.06, e * d),
                f.at(u, high + 0.24, e * 0.16),
                f.at(-u, high + 0.24, e * 0.16),
            ];
            b.quad(p.frosted, pane);
            for i in 0..=6 {
                let t = i as f32 / 6.0;
                let bar = [pane[0].lerp(pane[1], t), pane[3].lerp(pane[2], t)];
                b.pipe(metal, &bar, 0.025, 4);
            }
            let end = [
                f.at(e * u, foot, -d),
                f.at(e * u, foot, d),
                f.at(e * u, high + 0.24, 0.0),
            ];
            b.tri(metal, end);
            b.tri(metal, [end[1], end[0], end[2]]);
        }
        let u = GLASS[0] + 0.1;
        b.bar(metal, f, -u, u, high + 0.2, high + 0.32, -0.2, 0.2, 0);
        self.eaves(b, frame, f, ridge);
    }

    /// Westminster's leaf of glass over the stairs, between two white ribs
    /// which meet the platform.
    fn arch(&self, b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
        /// Meters across at the feet.
        const FEET: f32 = 3.0;
        let [long, half] = self.half().to_array();
        let white = p.painted(rgb(self.frame));
        let n = if fine { 16 } else { 8 };
        let at = |i: i32, side: f32| {
            let x = i as f32 / n as f32 * 2.0 - 1.0;
            let k = 1.0 - x * x;
            let d = FEET / 2.0 + (half - FEET / 2.0) * k.sqrt();
            f.at(x * long, self.rise * k, side * d)
        };
        for i in 1..n - 1 {
            b.quad(
                p.frosted,
                [at(i, -1.0), at(i + 1, -1.0), at(i + 1, 1.0), at(i, 1.0)],
            );
        }
        for i in 1..n {
            b.pipe(white, &[at(i, -1.0), at(i, 1.0)], 0.07, 4);
        }
        let sides = if fine { 8 } else { 4 };
        for side in [-1.0f32, 0.0, 1.0] {
            let path: Vec<Vec3> = (0..=n).map(|i| at(i, side)).collect();
            b.pipe(white, &path, if side == 0.0 { 0.08 } else { 0.17 }, sides);
        }
    }
}

/// A triangle of metal, with the side that faces up in `top`.
fn facet(b: &mut Builder, top: Skin, under: Skin, t: [Vec3; 3]) {
    let up = (t[1] - t[0]).cross(t[2] - t[0]).z > 0.0;
    let back = [t[1], t[0], t[2]];
    let (over, below) = if up { (t, back) } else { (back, t) };
    b.tri(top, over);
    b.tri(under, below.map(|p| p - Vec3::Z * 0.05));
}

/// A standing seam from the eaves toward the ridge.
fn seam(b: &mut Builder, metal: Skin, p: Vec3, r: Vec3) {
    let lip = Vec3::Z * 0.04;
    b.quad(metal, [p, r, r + lip, p + lip]);
    b.quad(metal, [r, p, p + lip, r + lip]);
}

/// A deep gutter at the edge of a roof.
fn gutter(b: &mut Builder, skin: Skin, f: &Frame, p: Vec3, q: Vec3) {
    let up = f.up * 0.08;
    fascia(b, skin, p + up, q + up);
    b.pipe(skin, &[p - f.up * 0.05, q - f.up * 0.05], 0.1, 6);
}
