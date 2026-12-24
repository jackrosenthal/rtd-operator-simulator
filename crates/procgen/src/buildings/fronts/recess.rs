//! Storefronts and entrances which stand back from the wall.

use glam::Vec3;
use serde::Deserialize;

use super::{Along, Elevation, Finish, Tone, dark};
use crate::facades::{self, Detail, Fill, Opening, Window};
use crate::kit::{Builder, Frame, Skin, WHITE, rgb, skip};
use crate::letters;
use crate::palette::{Font, Glass, Lamp, Text};

/// Opening in the wall with the glass behind.  Points in the bay count from
/// the left jamb and from the wall; depths are negative.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recess {
    pub at: Along,
    pub v: f32,
    pub w: f32,
    pub h: f32,
    depth: f32,
    /// Jambs.
    lining: Finish,
    /// Dark ceiling, and the floor behind the ledge.
    soffit: Tone,
    glass: Glass,
    #[serde(default = "dark")]
    frame: Tone,
    /// Line of the glass in the plan; straight across when empty.
    #[serde(default)]
    plan: Vec<[f32; 2]>,
    /// Panes in each stretch of glass.
    #[serde(default = "three")]
    panes: u8,
    /// Height of the glass above the ledge; panels slope down from there.
    #[serde(default)]
    sill: f32,
    #[serde(default)]
    panels: Option<Tone>,
    /// Steel posts by both jambs.
    #[serde(default)]
    posts: Option<Tone>,
    /// Bottoms of pale blocks in the right jamb.
    #[serde(default)]
    blocks: Vec<f32>,
    /// Round lamps in the ceiling: columns and rows.
    #[serde(default)]
    lamps: [u32; 2],
    steps: Option<Steps>,
    letters: Option<Letters>,
}

fn three() -> u8 {
    3
}

/// Stairs up to a pair of doors in the first stretch of the glass.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Steps {
    n: u32,
    /// Height and depth of a step.
    size: [f32; 2],
    finish: Finish,
    /// Positions of the handrails across the bay.
    rails: Vec<f32>,
    /// Middle of the doors across the bay.
    doors: f32,
}

/// Solid letters between two rails across the bay.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Letters {
    text: String,
    /// Baseline above the base of the building.
    v: f32,
    h: f32,
    face: Tone,
    side: Tone,
    rail: Tone,
}

/// Blue sign with the wheelchair symbol and an arrow to the left.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Access {
    at: Along,
    /// Bottom edge.
    v: f32,
    text: [String; 2],
}

/// Diamond of paving bricks in the sidewalk.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inlay {
    at: Along,
    /// Distance of the middle from the wall.
    out: f32,
    size: [f32; 2],
    border: Finish,
    field: Finish,
}

impl Elevation<'_> {
    pub fn recess(&self, b: &mut Builder, s: &Recess) {
        for u in s.at.centers(self.len) {
            let left = u - s.w / 2.0;
            let f = self.f.moved(left, 0.0, 0.0);
            if self.near() {
                self.bay(b, s, &f, left);
            } else {
                let p = self.c.palette;
                let low = s.v + s.sill;
                let below = Skin::new(p.void, WHITE);
                b.rect(below, &f, 0.0, s.w, s.v, low, 0.03);
                let win = Window::new(s.glass, s.frame.0, s.panes, 1);
                facades::window(b, p, &f, [0.0, s.w, low, s.v + s.h], 0.03, &win, self.d);
            }
            if let Some(l) = &s.letters {
                self.letters(b, l, &f, s.w);
            }
        }
    }

    fn bay(&self, b: &mut Builder, s: &Recess, f: &Frame, left: f32) {
        let p = self.c.palette;
        let (w, top, back) = (s.w, s.v + s.h, -s.depth);
        let lining = self.skin(s.lining);
        let soffit = Skin::new(p.matte, s.soffit.0);
        // Jambs face each other.
        let jamb = |u: f32, n: Vec3| Frame {
            o: f.at(u, 0.0, 0.0),
            r: Vec3::Z.cross(n),
            n,
            ..*f
        };
        let (l, r) = (jamb(0.0, f.r), jamb(w, -f.r));
        b.shaded(170, |b| {
            b.rect(lining, &l, 0.0, s.depth, s.v, top, 0.0);
            b.rect(lining, &r, -s.depth, 0.0, s.v, top, 0.0);
            let pale = Skin::new(p.matte, rgb(0xb8a796));
            for &v in &s.blocks {
                b.bar(
                    pale,
                    &r,
                    -s.depth,
                    -0.02,
                    v,
                    v + 0.24,
                    0.0,
                    0.015,
                    skip::BACK,
                );
            }
        });
        b.shaded(120, |b| {
            b.rect(
                soffit,
                &facades::shelf_down(f, 0.0, top),
                0.0,
                w,
                back,
                0.0,
                0.0,
            );
            let floor = f.shelf(0.0, s.v, 0.0);
            b.rect(soffit, &floor, 0.0, w, 0.0, s.depth, 0.0);
        });
        if let Some(t) = s.posts {
            let steel = Skin::new(p.matte, t.0);
            for u in [0.0, w - 0.24] {
                b.bar(steel, f, u, u + 0.24, s.v, top, -0.62, -0.38, skip::CAPS);
            }
        }
        let rise = s.steps.as_ref().map_or(0.0, |x| x.n as f32 * x.size[0]);
        let straight = vec![[0.0, back], [w, back]];
        let plan = if s.plan.is_empty() {
            &straight
        } else {
            &s.plan
        };
        for (i, q) in plan.windows(2).enumerate() {
            let [a, z] = [q[0], q[1]].map(|q| f.at(q[0], 0.0, q[1]));
            let g = Frame::wall(a, z);
            let len = a.distance(z);
            let doors = s.steps.as_ref().filter(|_| i == 0).map(|x| x.doors);
            b.shaded(40, |b| {
                self.glazed(b, s, &g, len, [s.v + s.sill.max(rise), top], doors);
            });
            if s.sill > 0.0 && rise == 0.0 {
                self.panels(b, s, f, [q[0], q[1]]);
            }
        }
        for k in 0..s.lamps[0] * s.lamps[1] {
            let (x, y) = (k % s.lamps[0], k / s.lamps[0]);
            let u = w * (x as f32 + 0.5) / s.lamps[0] as f32;
            let d = back * (y as f32 + 0.35) / s.lamps[1] as f32;
            let at = f.at(u, top - 0.01, d);
            b.disc(Skin::new(p.steel, WHITE), at, -Vec3::Z, 0.11, 12);
            b.disc(
                p.lamp(Lamp::Ceiling),
                at - Vec3::Z * 0.004,
                -Vec3::Z,
                0.085,
                12,
            );
            if self.d == self.c.finest {
                self.c.spot(at, -Vec3::Z, [1.0, 0.86, 0.68], 130.0, 7.0);
            }
        }
        if let Some(x) = &s.steps {
            self.steps(b, x, f, left, s);
        }
    }

    /// One stretch of glass from the ledge or the landing to the ceiling.
    fn glazed(
        &self,
        b: &mut Builder,
        s: &Recess,
        g: &Frame,
        len: f32,
        [v0, v1]: [f32; 2],
        doors: Option<f32>,
    ) {
        let p = self.c.palette;
        let frame = s.frame.0;
        if s.glass == Glass::Dark {
            b.rect(p.film, g, 0.0, len, v0, v1, 0.002);
        }
        let Some(c) = doors else {
            let across = if s.plan.len() > 2 { 1 } else { s.panes };
            let win = Window::new(s.glass, frame, across, 2);
            facades::window(b, p, g, [0.0, len, v0, v1], 0.0, &win, self.d);
            return;
        };
        /// Width and height of the pair.
        const LEAVES: [f32; 2] = [1.86, 2.25];
        let (a, z) = (c - LEAVES[0] / 2.0, c + LEAVES[0] / 2.0);
        let head = v0 + LEAVES[1];
        let one = Window::new(s.glass, frame, 1, 2);
        let whole = Window::new(s.glass, frame, 1, 1);
        facades::window(b, p, g, [0.0, a, v0, v1], 0.0, &one, self.d);
        facades::window(b, p, g, [z, len, v0, v1], 0.0, &one, self.d);
        facades::window(b, p, g, [a, z, head, v1], 0.0, &whole, self.d);
        for k in [0.0, 1.0] {
            let leaf = LEAVES[0] / 2.0;
            let l = a + k * leaf;
            let win = Window::new(s.glass, frame, 1, 1);
            facades::window(b, p, g, [l, l + leaf, v0, head], 0.0, &win, self.d);
            let rail = Skin::new(p.paint, frame);
            b.bar(rail, g, l, l + leaf, v0, v0 + 0.22, 0.0, 0.05, skip::BACK);
            let u = c + if k == 0.0 { -0.09 } else { 0.09 };
            let pull = [
                g.at(u, v0 + 0.95, 0.04),
                g.at(u, v0 + 0.95, 0.1),
                g.at(u, v0 + 1.2, 0.1),
                g.at(u, v0 + 1.2, 0.04),
            ];
            b.pipe(rail, &pull, 0.013, 5);
        }
    }

    /// Sloped panels from the glass down to the ledge.
    fn panels(&self, b: &mut Builder, s: &Recess, f: &Frame, [a, z]: [[f32; 2]; 2]) {
        let Some(tone) = s.panels else { return };
        let skin = Skin::new(self.c.palette.paint, tone.0);
        let (low, high) = (s.v + 0.04, s.v + s.sill);
        let foot = -0.16;
        let n = u32::from(s.panes);
        for i in 0..n {
            let at = |t: f32, up: f32, out: f32| {
                let (u, d) = (a[0] + (z[0] - a[0]) * t, a[1] + (z[1] - a[1]) * t);
                f.at(u, low + (high - low) * up, foot + (d - foot) * up + out)
            };
            let gap = 0.012;
            let (t0, t1) = (i as f32 / n as f32 + gap, (i + 1) as f32 / n as f32 - gap);
            b.quad(
                skin,
                [
                    at(t0, 0.0, 0.0),
                    at(t1, 0.0, 0.0),
                    at(t1, 1.0, 0.0),
                    at(t0, 1.0, 0.0),
                ],
            );
            let seam = skin.shaded(0.4);
            let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            b.quad(
                seam,
                [
                    at(t0, 0.0, -0.03),
                    at(t1, 0.0, -0.03),
                    at(t1, 1.0, -0.03),
                    at(t0, 1.0, -0.03),
                ],
            );
        }
        let bar = Skin::new(self.c.palette.paint, s.frame.0);
        b.bar(
            bar,
            f,
            a[0],
            z[0],
            high - 0.03,
            high + 0.05,
            a[1].min(z[1]),
            a[1].max(z[1]) + 0.1,
            0,
        );
    }

    fn steps(&self, b: &mut Builder, x: &Steps, f: &Frame, left: f32, s: &Recess) {
        let stone = self.skin(x.finish);
        let [rise, run] = x.size;
        let foot = self.ground(left + s.w / 2.0, 0.2).min(0.0);
        for i in 0..x.n {
            let (top, front) = ((i + 1) as f32 * rise, i as f32 * -run);
            let low = if i == 0 { foot - 0.1 } else { top - rise };
            let omit = skip::BACK | skip::ENDS | skip::BOTTOM;
            b.bar(stone, f, 0.0, s.w, low, top, -s.depth, front, omit);
            // The nosing catches the light.
            let edge = stone.shaded(1.25);
            b.bar(
                edge,
                f,
                0.0,
                s.w,
                top - 0.035,
                top + 0.002,
                front - 0.05,
                front + 0.02,
                skip::ENDS,
            );
        }
        let p = self.c.palette;
        let brass = Skin::new(p.paint, rgb(0x7a5c2c));
        let steel = Skin::new(p.paint, rgb(0x4a443d));
        let landing = x.n as f32 * rise;
        let back = -(x.n as f32 - 1.0) * run - 0.25;
        for &u in &x.rails {
            let (low, high) = ([rise, 0.18], [landing, back]);
            let on = |[v, d]: [f32; 2], up: f32| f.at(u, v + up, d);
            let path = [
                on(high, 0.74),
                on([landing, back - 0.13], 0.74),
                on([landing, back - 0.13], 0.95),
                on(high, 0.95),
                on(low, 0.92),
                on([rise, 0.42], 0.92),
                on([rise, 0.42], 0.72),
                on(low, 0.72),
            ];
            b.pipe(brass, &bent(&path, 0.09), 0.021, 8);
            b.pipe(steel, &[on(low, 0.6), on(high, 0.62)], 0.017, 6);
            b.pipe(steel, &[on(low, -rise), on(low, 0.92)], 0.02, 6);
            b.pipe(steel, &[on(high, 0.0), on(high, 0.95)], 0.02, 6);
        }
    }

    fn letters(&self, b: &mut Builder, s: &Letters, f: &Frame, w: f32) {
        let p = self.c.palette;
        let rail = Skin::new(p.paint, s.rail.0);
        const TALL: f32 = 0.045;
        for v in [s.v - TALL, s.v + s.h] {
            b.bar(rail, f, 0.0, w, v, v + TALL, -0.34, -0.2, 0);
        }
        let face = Skin::new(p.paint, s.face.0);
        if self.near() {
            let side = Skin::new(p.matte, s.side.0);
            let line = ([face, side], (Font::Sans, s.h));
            let u = [0.03, w - 0.03];
            let f = f.moved(0.0, s.v, 0.0);
            letters::raised(b, line.0, &f, line.1, u, [-0.32, -0.21], &s.text);
        } else {
            let t = Text::new(Font::Sans, s.h, s.face.0);
            p.write_within(b, f, t, [w / 2.0, s.v, 0.05], w, &s.text);
        }
    }

    pub fn access(&self, b: &mut Builder, s: &Access) {
        let p = self.c.palette;
        // Scales the drawing below to 12 by 18 inches.
        const K: f32 = 0.9;
        let [w, h] = [0.34, 0.508];
        for u in s.at.centers(self.len) {
            let f = self.f.moved(u - w * K / 2.0, s.v, 0.02);
            let blue = Skin::new(p.sheeting, rgb(0x1a78c4));
            b.bar(blue, &f, 0.0, w * K, 0.0, h * K, -0.02, 0.0, skip::BACK);
            let white = Skin::new(p.sheeting, WHITE);
            let line = |b: &mut Builder, a: [f32; 2], z: [f32; 2], t: f32| {
                let (dx, dy) = (z[0] - a[0], z[1] - a[1]);
                let k = t / 2.0 / dx.hypot(dy);
                let (nx, ny) = (-dy * k, dx * k);
                let at = |x: f32, y: f32| f.at(x * K, y * K, 0.004);
                b.quad(
                    white,
                    [
                        at(a[0] - nx, a[1] - ny),
                        at(z[0] - nx, z[1] - ny),
                        at(z[0] + nx, z[1] + ny),
                        at(a[0] + nx, a[1] + ny),
                    ],
                );
            };
            // The wheel, open at the footrest.
            let wheel = |i: u32| {
                let a = (100.0 + 24.0 * i as f32).to_radians();
                [0.155 + 0.055 * a.cos(), 0.305 + 0.055 * a.sin()]
            };
            for i in 0..11 {
                line(b, wheel(i), wheel(i + 1), 0.012);
            }
            b.disc(white, f.at(0.14 * K, 0.45 * K, 0.004), f.n, 0.017 * K, 10);
            line(b, [0.143, 0.43], [0.152, 0.335], 0.02);
            line(b, [0.146, 0.385], [0.2, 0.385], 0.012);
            line(b, [0.15, 0.342], [0.21, 0.342], 0.016);
            line(b, [0.207, 0.346], [0.228, 0.282], 0.016);
            line(b, [0.224, 0.283], [0.252, 0.292], 0.014);
            for (i, t) in s.text.iter().enumerate() {
                let style = Text::new(Font::Sans, 0.034 * K, WHITE);
                let at = [w * K / 2.0, (0.17 - 0.055 * i as f32) * K, 0.0];
                p.write_within(b, &f, style, at, (w - 0.05) * K, t);
            }
            line(b, [0.09, 0.06], [0.26, 0.06], 0.014);
            line(b, [0.08, 0.06], [0.115, 0.085], 0.014);
            line(b, [0.115, 0.035], [0.08, 0.06], 0.014);
        }
    }

    pub fn inlay(&self, b: &mut Builder, s: &Inlay) {
        if self.d == Detail::Far {
            return;
        }
        let [w, h] = s.size;
        let [border, field] = [s.border, s.field].map(|f| self.skin(f));
        for u in s.at.centers(self.len) {
            let at = |x: f32, y: f32| {
                let (u, d) = (u + x * w / 2.0, s.out + y * h / 2.0);
                self.f.at(u, self.ground(u, d) + 0.014, d)
            };
            // Seen from above, `d` runs down.
            const TIPS: [[f32; 2]; 4] = [[-1.0, 0.0], [0.0, 1.0], [1.0, 0.0], [0.0, -1.0]];
            const INNER: f32 = 0.52;
            for i in 0..4 {
                let (a, z) = (TIPS[i], TIPS[(i + 1) % 4]);
                let m = INNER;
                b.quad(
                    border,
                    [
                        at(a[0], a[1]),
                        at(z[0], z[1]),
                        at(z[0] * m, z[1] * m),
                        at(a[0] * m, a[1] * m),
                    ],
                );
            }
            b.quad(field, TIPS.map(|t| at(t[0] * INNER, t[1] * INNER)));
        }
    }

    /// Doors of a plain opening.
    pub fn doors(&self, b: &mut Builder, f: &Frame, r: [f32; 4], d: f32, frame: Tone) {
        let [u0, u1, v0, _] = r;
        let o = Opening::new((u0 + u1) / 2.0, u1 - u0, v0, 2.3, Fill::GlassDoor(frame.0));
        let deep = f.moved(0.0, 0.0, d);
        let wall = Skin::new(self.c.palette.paint, frame.0);
        facades::fill(b, self.c.palette, &deep, wall, &o, self.d);
    }
}

/// Rounds the corners of a path, from `r` before each one to `r` after.
fn bent(path: &[Vec3], r: f32) -> Vec<Vec3> {
    let mut out = vec![path[0]];
    for w in path.windows(3) {
        let [a, z] = [w[0], w[2]].map(|q| {
            let way = q - w[1];
            w[1] + way * (r / way.length()).min(0.5)
        });
        out.extend((0..=4).map(|i| {
            let t = i as f32 / 4.0;
            a.lerp(w[1], t).lerp(w[1].lerp(z, t), t)
        }));
    }
    out.push(path[path.len() - 1]);
    out
}
