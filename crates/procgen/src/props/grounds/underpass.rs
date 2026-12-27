//! Underpasses below streets: the lining, and the faces around both openings.

use glam::{DVec2, Vec2, Vec3};
use rtd_render::{Light, kelvin};
use serde::Deserialize;

use super::super::Site;
use super::edges;
use crate::buildings::fronts::{Finish, Tone};
use crate::kit::{Builder, Frame, Rng, Skin};
use crate::letters;
use crate::palette::{Font, Lamp};

/// Straight box between the walls of two portals.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Underpass {
    /// Middle of the opening at both ends.
    line: [[f32; 2]; 2],
    /// Between the walls.
    wide: f32,
    /// Elevations of the floor at both ends.
    floor: [f32; 2],
    /// How far the middle lies above the line between both ends.
    #[serde(default)]
    crown: f32,
    /// Covers the floor, where the map's tunnel is narrower than the box.
    bed: Option<Finish>,
    /// Floor to ceiling.
    rise: f32,
    lining: Finish,
    ceiling: Finish,
    relief: Option<Relief>,
    /// Color of a strip of the floor along each wall, and the width.
    strip: Option<(Finish, f32)>,
    lamps: Lamps,
    /// Whether daylight reaches in at both ends.
    #[serde(default)]
    daylight: bool,
    /// At the first end of the line, and at the second.
    portal: [Portal; 2],
}

/// What stands out from the walls.
#[derive(Clone, Copy, Debug, Deserialize)]
enum Relief {
    /// Trunks whose roots reach down through layers of soil.
    Roots,
    /// Straight ribs at several slopes.
    Lines,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lamps {
    /// Meters between lamps of a row.
    every: f32,
    /// From the walls to a row in the ceiling, or how far below the ceiling a
    /// row in the walls is.
    inset: f32,
    /// Width of a lamp.
    size: f32,
    /// Whether the lamps are round, and in the walls.
    #[serde(default)]
    walls: bool,
    /// Whether the lenses glow against a sunlit street, as new LED lamps do.
    #[serde(default)]
    bright: bool,
    /// Whether the track's lamps light the tunnel.
    #[serde(default)]
    track: bool,
}

/// Wall around an opening.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Portal {
    /// Ends of the wall, left and right as seen from outside.
    face: [[f32; 2]; 2],
    /// Elevation of the top at both ends, with the cap.
    top: [f32; 2],
    #[serde(default = "deep")]
    thick: f32,
    /// Heights of the arch over the floor at the sides, and in the middle.
    arch: [f32; 2],
    finish: Finish,
    cap: Option<Finish>,
    /// Finish and width of the edge of the arch, which stands out.
    band: Option<(Finish, f32)>,
    /// Height of a railing on top.
    rail: Option<f32>,
    /// Height of a chain-link fence on top.
    link: Option<f32>,
    words: Option<Words>,
}

fn deep() -> f32 {
    0.6
}

/// Letters over the middle of the opening.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Words {
    text: String,
    high: f32,
    wide: f32,
    /// Elevation of the foot of the letters.
    up: f32,
    color: Tone,
    plaque: Option<Finish>,
}

fn cross(a: Vec2, b: Vec2) -> f32 {
    a.perp_dot(b)
}

impl Underpass {
    fn ends(&self) -> [Vec2; 2] {
        self.line.map(Vec2::from)
    }

    pub(super) fn middle(&self) -> Vec2 {
        let [a, b] = self.ends();
        a.midpoint(b)
    }

    /// Whether a place of the map's tunnel lies inside.
    pub(super) fn holds(&self, p: DVec2) -> bool {
        /// The map's line may be off, and may reach out of the opening.
        const PAST: f32 = 9.0;
        let ends = self.ends();
        let along = (ends[1] - ends[0]).normalize_or_zero() * PAST;
        let (far, _) = crate::kit::segment(p.as_vec2(), ends[0] - along, ends[1] + along);
        far < self.wide / 2.0 + 3.0
    }

    /// Ends of the walls of both portals.
    pub(super) fn faces(&self) -> impl Iterator<Item = [Vec2; 2]> {
        self.portal.iter().map(|w| w.face.map(Vec2::from))
    }

    /// Where the wall at `side` meters left of the middle meets the face of a
    /// portal, moved into the box by `back`.
    fn corner(&self, end: usize, side: f32, back: f32) -> Vec2 {
        let [a, b] = self.ends();
        let way = (b - a).normalize_or(Vec2::X);
        let p = &self.portal[end];
        let [l, r] = p.face.map(Vec2::from);
        // The outside is on the right of the face.
        let run = (r - l).normalize_or(Vec2::X);
        let foot = l + run.perp() * back;
        let at = [a, b][end] + way.perp() * side;
        at - way * (cross(at - foot, run) / cross(way, run))
    }

    /// How far the floor and the ceiling lie above the first end's.
    fn climb(&self, p: Vec2) -> f32 {
        let [a, b] = self.ends();
        let way = b - a;
        let t = (p - a).dot(way) / way.length_squared().max(1.0);
        let t = t.clamp(0.0, 1.0);
        (self.floor[1] - self.floor[0]) * t + self.crown * 4.0 * t * (1.0 - t)
    }

    pub(super) fn solids(&self) -> impl Iterator<Item = ([Vec2; 2], [f32; 2])> {
        let half = self.wide / 2.0;
        // The street lies close above the ceiling.
        let [low, high] = [
            self.floor[0].min(self.floor[1]),
            self.floor[0].max(self.floor[1]),
        ];
        let z = [low - 0.3, high + self.rise * 0.7];
        let sides = [half, -half].map(|x| ([0, 1].map(|end| self.corner(end, x, 0.0)), z));
        let faces = self.portal.iter().map(move |p| {
            // The spandrel stands above the box.
            let top = p.top[0].max(p.top[1]);
            (p.face.map(Vec2::from), [z[1], top])
        });
        sides.into_iter().chain(faces)
    }

    pub(super) fn draw(&self, s: &mut Site) {
        let half = self.wide / 2.0;
        let palette = s.lib.palette.clone();
        let (lining, ceiling) = (self.lining.skin(&palette), self.ceiling.skin(&palette));
        let floors = self.floor.map(|z| s.local(Vec3::Z * z).z);
        let origin = s.local(Vec3::ZERO).truncate();
        let climb = |p: Vec2| self.climb(p - origin);
        // Corners of the box: end, and side.
        let box_ = [0, 1].map(|end| {
            let back = self.portal[end].thick;
            [half, -half].map(|x| (origin + self.corner(end, x, back)).extend(floors[0]))
        });
        let bed = self.bed.map(|bed| {
            /// Meters past the openings.
            const PAST: f32 = 0.1;
            let ends = [0, 1].map(|end| {
                let at = |x| origin + self.corner(end, x, -PAST);
                [half, -half].map(|x| at(x).extend(floors[0]))
            });
            (bed.skin(&palette), ends)
        });
        // Pieces which follow the crown.
        let n = if self.crown == 0.0 { 1 } else { 10 };
        let steps = || (0..n).map(move |i| [i, i + 1].map(|k| k as f32 / n as f32));
        let up = Vec3::Z * self.rise;
        // Seen from inside, the left wall runs forward, and the right one back.
        let walls = [
            Frame::wall(box_[0][0], box_[1][0]),
            Frame::wall(box_[1][1], box_[0][1]),
        ];
        let long = [
            box_[0][0].distance(box_[1][0]),
            box_[0][1].distance(box_[1][1]),
        ];
        for (fine, out) in [(true, &mut s.near), (false, &mut s.far)] {
            let mark = out.mark();
            out.shaded(40, |out| {
                for (i, f) in walls.iter().enumerate() {
                    match self.relief.filter(|_| fine) {
                        Some(Relief::Roots) => {
                            layers(out, lining, f, long[i], self.rise, i as f32 * 2.1);
                            roots(out, lining, f, long[i], self.rise, i as u64);
                        }
                        Some(Relief::Lines) => {
                            out.rect(lining, f, 0.0, long[i], -0.2, self.rise, 0.0);
                            ribs(out, lining, f, long[i], self.rise);
                        }
                        None => {
                            for [a, b] in steps() {
                                let [a, b] = [a, b].map(|t| t * long[i]);
                                out.rect(lining, f, a, b, -0.2, self.rise, 0.0);
                            }
                        }
                    }
                    if let Some((finish, wide)) = self.strip {
                        let skin = finish.skin(&palette);
                        out.rect(
                            skin,
                            &f.shelf(0.0, 0.015, 0.0),
                            0.0,
                            long[i],
                            -wide,
                            0.0,
                            0.0,
                        );
                    }
                }
                let across =
                    |[near, far]: [[Vec3; 2]; 2], t: f32| [0, 1].map(|i| near[i].lerp(far[i], t));
                for t in steps() {
                    let [[a, b], [d, c]] = t.map(|t| across(box_, t));
                    out.quad(ceiling, [a + up, d + up, c + up, b + up]);
                    if let Some((skin, ends)) = bed {
                        let [[a, b], [d, c]] = t.map(|t| across(ends, t));
                        out.quad(skin, [a, b, c, d]);
                    }
                }
            });
            out.raise(mark, climb);
        }
        let mark = s.near.mark();
        self.light(s, &walls, long);
        s.near.raise(mark, climb);
        for (end, floor) in floors.into_iter().enumerate() {
            self.face(s, end, floor, ceiling);
        }
    }

    fn light(&self, s: &mut Site, walls: &[Frame; 2], long: [f32; 2]) {
        /// One light of the renderer stands for lamps this close by.
        const SHARE: f32 = 6.0;
        let l = &self.lamps;
        let (lens, candela) = if l.bright {
            (Lamp::Street, 700.0)
        } else {
            (Lamp::Ceiling, 260.0)
        };
        let glow = s.lib.palette.lamp(lens);
        let dark = s.lib.palette.painted(crate::kit::rgb(0x2a2a2a));
        for (f, long) in walls.iter().zip(long) {
            let n = (long / l.every).floor().max(1.0) as usize;
            for i in 0..n {
                let u = long * (i as f32 + 0.5) / n as f32;
                if l.walls {
                    let c = f.at(u, self.rise - l.inset, 0.03);
                    s.near.disc(dark, c, f.n, l.size * 0.62, 16);
                    s.near.disc(glow, c + f.n * 0.01, f.n, l.size / 2.0, 16);
                } else {
                    let half = l.size / 2.0;
                    // Looks down from the ceiling.
                    let c = Frame {
                        o: f.at(u, self.rise, l.inset),
                        r: f.r,
                        up: f.n,
                        n: Vec3::NEG_Z,
                    };
                    let wide = half + 0.04;
                    s.near.rect(dark, &c, -wide, wide, -wide, wide, 0.01);
                    s.near.rect(glow, &c, -half, half, -half, half, 0.02);
                }
            }
        }
        if l.track {
            return;
        }
        let [a, b] = self.ends();
        for (p, z) in [a, b].into_iter().zip(self.floor).filter(|_| self.daylight) {
            let at = p.extend(z + self.rise / 2.0).as_dvec3();
            let shares = [(0.025, 8.0), (0.01, 18.0)];
            let day = shares.map(|(share, range)| Light::daylight(at, share, range));
            s.out.always.extend(day);
        }
        let n = (a.distance(b) / SHARE).round().max(1.0);
        for i in 0..n as usize {
            let p = a.lerp(b, (i as f32 + 0.5) / n);
            let up = self.rise - 0.3;
            let at = p.extend(self.floor[0] + self.climb(p) + up).as_dvec3();
            let light = Light::point(at, kelvin(4000.0), candela, 13.0);
            s.out.always.push(light.in_hall(up));
        }
    }

    fn face(&self, s: &mut Site, end: usize, floor: f32, ceiling: Skin) {
        const PARTS: usize = 14;
        /// How far the band and the cap stand out.
        const PROUD: f32 = 0.05;
        const SLAB: f32 = 0.12;
        let p = &self.portal[end];
        let palette = s.lib.palette.clone();
        let wall = p.finish.skin(&palette);
        let origin = s.local(Vec3::ZERO).truncate();
        let base = s.local(Vec3::ZERO).z;
        let [l, r] = p.face.map(|q| (origin + Vec2::from(q)).extend(floor));
        let f = Frame::wall(l, r);
        let long = l.distance(r);
        let slab = if p.cap.is_some() { SLAB } else { 0.0 };
        let top = |u: f32| base + p.top[0] + (p.top[1] - p.top[0]) * u / long - floor;
        let half = self.wide / 2.0;
        let mut open = [half, -half].map(|x| {
            let q = origin + self.corner(end, x, 0.0);
            (q.extend(floor) - l).dot(f.r)
        });
        open.sort_by(f32::total_cmp);
        let [from, to] = open;
        // The box may meet the wall at an angle.
        let behind = self.corner(end, half, p.thick) - self.corner(end, half, 0.0);
        let slip = behind.dot(f.r.truncate());
        let [spring, crown] = p.arch;
        // Part of a circle, close enough to a parabola where the arch is flat.
        let arch = |u: f32| {
            let k = (u - from) / (to - from) * 2.0 - 1.0;
            spring + (crown - spring) * (1.0 - k * k)
        };
        let cuts: Vec<f32> = (0..=PARTS)
            .map(|i| from + (to - from) * i as f32 / PARTS as f32)
            .collect();
        for (fine, out) in [(true, &mut s.near), (false, &mut s.far)] {
            for (d, g) in [(0.0, f), (p.thick, f.moved(long, 0.0, -p.thick).flipped())] {
                // Places along the wall as seen from this side.
                let turn = |u: f32| if d > 0.0 { long - u } else { u };
                let mut piece = |a: f32, b: f32, low: [f32; 2]| {
                    let (mut a, mut b) = ((a, low[0]), (b, low[1]));
                    if d > 0.0 {
                        (a, b) = (b, a);
                    }
                    let corner = |u: f32, v: f32| (g.at(turn(u), v, 0.0), Vec2::new(turn(u), v));
                    let c = [
                        corner(a.0, a.1),
                        corner(b.0, b.1),
                        corner(b.0, top(b.0) - slab),
                        corner(a.0, top(a.0) - slab),
                    ];
                    out.quad_uv(wall, c.map(|c| c.0), c.map(|c| c.1));
                };
                let slip = if d > 0.0 { slip } else { 0.0 };
                piece(0.0, from + slip, [-0.3; 2]);
                piece(to + slip, long, [-0.3; 2]);
                for w in cuts.windows(2) {
                    piece(w[0] + slip, w[1] + slip, [arch(w[0]), arch(w[1])]);
                }
            }
            // The soffit, and both sides of the opening.
            for w in cuts.windows(2) {
                let [a, b] = [w[0], w[1]];
                out.quad(
                    ceiling,
                    [
                        f.at(a + slip, arch(a), -p.thick),
                        f.at(b + slip, arch(b), -p.thick),
                        f.at(b, arch(b), 0.0),
                        f.at(a, arch(a), 0.0),
                    ],
                );
            }
            let jamb = |u: f32, d: f32, v: f32| f.at(u, v, d);
            out.quad(
                wall,
                [
                    jamb(from, 0.0, -0.3),
                    jamb(from + slip, -p.thick, -0.3),
                    jamb(from + slip, -p.thick, spring),
                    jamb(from, 0.0, spring),
                ],
            );
            out.quad(
                wall,
                [
                    jamb(to + slip, -p.thick, -0.3),
                    jamb(to, 0.0, -0.3),
                    jamb(to, 0.0, spring),
                    jamb(to + slip, -p.thick, spring),
                ],
            );
            if let Some((finish, wide)) = p.band {
                let skin = finish.skin(&palette);
                for w in cuts.windows(2) {
                    let [a, b] = [w[0], w[1]];
                    let at = |u: f32, v: f32, d: f32| f.at(u, arch(u) + v, d);
                    out.quad(
                        skin,
                        [
                            at(a, 0.0, PROUD),
                            at(b, 0.0, PROUD),
                            at(b, wide, PROUD),
                            at(a, wide, PROUD),
                        ],
                    );
                    if fine {
                        out.quad(
                            skin,
                            [
                                at(a, wide, PROUD),
                                at(b, wide, PROUD),
                                at(b, wide, 0.0),
                                at(a, wide, 0.0),
                            ],
                        );
                        out.quad(
                            skin,
                            [
                                at(a, 0.0, 0.0),
                                at(b, 0.0, 0.0),
                                at(b, 0.0, PROUD),
                                at(a, 0.0, PROUD),
                            ],
                        );
                    }
                }
            }
            if let Some(cap) = p.cap {
                let skin = cap.skin(&palette);
                let ends = [0.0, long].map(|u| (u, top(u)));
                let (front, back) = (PROUD, -p.thick - PROUD);
                let at = |(u, v): (f32, f32), down: f32, d: f32| f.at(u, v - down, d);
                let [a, b] = ends;
                for q in [
                    [
                        at(a, SLAB, front),
                        at(b, SLAB, front),
                        at(b, 0.0, front),
                        at(a, 0.0, front),
                    ],
                    [
                        at(b, SLAB, back),
                        at(a, SLAB, back),
                        at(a, 0.0, back),
                        at(b, 0.0, back),
                    ],
                    [
                        at(a, 0.0, front),
                        at(b, 0.0, front),
                        at(b, 0.0, back),
                        at(a, 0.0, back),
                    ],
                ] {
                    out.quad(skin, q);
                }
            }
            if let Some(w) = &p.words {
                let u = (from + to) / 2.0;
                let g = f.moved(u, base + w.up - floor, 0.0);
                let half = w.wide / 2.0;
                let mut face = 0.0;
                if let Some(plaque) = w.plaque {
                    face = 0.05;
                    let edge = w.high * 0.6;
                    let skin = plaque.skin(&palette);
                    let (u, v) = (half + edge, w.high + edge);
                    out.bar(skin, &g, -u, u, -edge, v, 0.0, face, 0);
                }
                if fine {
                    let skin = palette.painted(w.color.0);
                    let font = (Font::Sans, w.high);
                    let d = [face, face + 0.03];
                    letters::raised(out, [skin; 2], &g, font, [-half, half], d, &w.text);
                }
            }
        }
        let n = (long / 2.4).ceil().max(1.0);
        let feet: Vec<Vec3> = (0..=n as usize)
            .map(|i| long * i as f32 / n)
            .map(|u| f.at(u, top(u), -p.thick / 2.0))
            .collect();
        if let Some(height) = p.rail {
            edges::fret(s, &feet, height);
        }
        if let Some(height) = p.link {
            edges::link(s, &feet, height);
        }
    }
}

/// Wall of wavy layers, each a little in front of or behind the next.
fn layers(b: &mut Builder, skin: Skin, f: &Frame, long: f32, high: f32, phase: f32) {
    const STEP: f32 = 0.45;
    /// Height of the upper edge as a share of the wall, and how far the layer
    /// stands out.
    const LAYERS: [(f32, f32); 5] = [
        (0.2, 0.06),
        (0.42, 0.02),
        (0.6, 0.0),
        (0.82, 0.05),
        (1.0, 0.09),
    ];
    let n = (long / STEP).ceil() as usize;
    let edge = |layer: usize, u: f32| {
        let (share, _) = LAYERS[layer];
        if share == 1.0 {
            return high;
        }
        let k = layer as f32 * 1.7 + phase;
        high * share + 0.17 * (u * 0.55 + k).sin() + 0.06 * (u * 1.9 + k * 2.3).sin()
    };
    for i in 0..n {
        let [a, z] = [i, i + 1].map(|i| long * i as f32 / n as f32);
        for (k, &(_, d)) in LAYERS.iter().enumerate() {
            let low = |u: f32| if k == 0 { -0.2 } else { edge(k - 1, u) };
            let c = [(a, low(a)), (z, low(z)), (z, edge(k, z)), (a, edge(k, a))];
            b.quad_uv(skin, c.map(|(u, v)| f.at(u, v, d)), c.map(Vec2::from));
            let Some(&(_, next)) = LAYERS.get(k + 1) else {
                continue;
            };
            let at = |u: f32, d: f32| f.at(u, edge(k, u), d);
            // The ledge looks up below a deeper layer, and down otherwise.
            if next < d {
                b.quad(skin, [at(a, d), at(z, d), at(z, next), at(a, next)]);
            } else {
                b.quad(
                    skin.shaded(0.8),
                    [at(a, d), at(z, d), at(z, next), at(a, next)],
                );
            }
        }
    }
}

/// Trunks which end in roots, and a stand of slender stems.
fn roots(b: &mut Builder, skin: Skin, f: &Frame, long: f32, high: f32, seed: u64) {
    const EVERY: f32 = 3.6;
    /// Depth of the middle of a root, whose back half is inside the wall.
    const DEEP: f32 = 0.07;
    let mut r = Rng::new(seed + 71);
    let count = (long / EVERY).floor() as usize;
    for i in 0..count {
        let u = long * (i as f32 + 0.5) / count as f32 + r.range(-0.3, 0.3);
        if i + 1 == count {
            for k in 0..11 {
                let foot = u - 1.5 + k as f32 * 0.28;
                let lean = r.range(-0.5, 0.7);
                let bend = f.at(foot + lean * 0.3, high * 0.5, DEEP + 0.03);
                let (a, z) = (
                    f.at(foot, 0.0, DEEP),
                    f.at(foot + lean, high * r.range(0.8, 1.0), DEEP),
                );
                b.tube(skin, a, bend, 0.07, 0.06, 6, false);
                b.tube(skin, bend, z, 0.06, 0.03, 6, false);
            }
            continue;
        }
        let neck = high * r.range(0.58, 0.68);
        let wide = r.range(0.17, 0.24);
        b.tube(
            skin,
            f.at(u, high, 0.04),
            f.at(u, neck, 0.05),
            wide,
            wide * 1.25,
            9,
            false,
        );
        let n = 7;
        for k in 0..n {
            let side = (k as f32 / (n - 1) as f32) * 2.0 - 1.0;
            let reach = side * r.range(0.8, 1.35);
            let fall = neck - (1.0 - side.abs() * 0.55) * neck * r.range(0.65, 0.95);
            let mut from = Vec2::new(u + side * wide * 0.9, neck + 0.08);
            let mut thick = r.range(0.085, 0.12);
            for step in 1..=4 {
                let t = step as f32 / 4.0;
                let to = Vec2::new(
                    u + side * wide + reach * t.powf(0.7) + r.range(-0.08, 0.08),
                    neck + (fall - neck) * t.powf(1.25),
                );
                let at = |q: Vec2| f.at(q.x, q.y, DEEP);
                b.tube(skin, at(from), at(to), thick, thick * 0.76, 7, step == 4);
                (from, thick) = (to, thick * 0.76);
            }
        }
    }
}

fn ribs(b: &mut Builder, skin: Skin, f: &Frame, long: f32, high: f32) {
    /// Leans of the ribs, in meters from foot to top.
    const LEANS: [f32; 5] = [0.9, -0.4, 1.8, 0.2, -1.3];
    let count = (long / 0.9) as usize;
    for i in 0..count {
        let foot = long * (i as f32 + 0.5) / count as f32;
        let top = (foot + LEANS[i % LEANS.len()]).clamp(0.05, long - 0.05);
        let [a, z] = [(foot, 0.0), (top, high)].map(|(u, v)| f.at(u, v, 0.0));
        b.tube(skin, a, z, 0.03, 0.03, 4, false);
    }
}
