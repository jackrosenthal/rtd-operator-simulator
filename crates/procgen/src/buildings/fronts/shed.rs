//! Lean-to roofs over a walk, and the lanterns below them.

use glam::Vec2;
use rtd_render::Light;
use serde::Deserialize;

use super::{Along, Elevation, Finish, Tone};
use crate::facades::Detail;
use crate::kit::{Builder, Frame, skip};
use crate::palette::Lamp;

/// Metal roof on timber joists, between two lines given by the height of the
/// deck's underside and the distance out.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shed {
    at: Along,
    w: f32,
    wall: [f32; 2],
    street: [f32; 2],
    roof: Finish,
    /// Underside of the deck.
    soffit: Finish,
    timber: Finish,
    joists: u32,
    /// Struts from the wall to every second joist.
    #[serde(default)]
    struts: bool,
    posts: Option<Posts>,
}

/// A post at both ends of each roof.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Posts {
    finish: Finish,
    /// Distance out of the feet.
    out: f32,
    /// From the end of the roof to the foot and to the top.
    #[serde(default)]
    inset: [f32; 2],
    r: f32,
    /// Height of wire mesh for vines around the foot.
    #[serde(default)]
    mesh: f32,
}

/// Box of amber glass which hangs from a rod.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lantern {
    at: Along,
    /// Bottom edge.
    v: f32,
    out: f32,
    #[serde(default = "size")]
    size: [f32; 2],
    #[serde(default = "one_meter")]
    rod: f32,
    color: Tone,
}

fn size() -> [f32; 2] {
    [0.3, 0.7]
}

fn one_meter() -> f32 {
    1.0
}

impl Elevation<'_> {
    pub fn shed(&self, b: &mut Builder, s: &Shed) {
        const DECK: f32 = 0.1;
        const JOIST: f32 = 0.26;
        const BEAM: f32 = 0.3;
        let run = Vec2::new(s.street[1] - s.wall[1], s.street[0] - s.wall[0]);
        let up = (self.f.n * run.x + self.f.up * run.y).normalize();
        // Seen from below, where `n` points.
        let f = Frame {
            o: self.f.at(0.0, s.wall[0], s.wall[1]),
            up,
            n: self.f.r.cross(up),
            ..self.f
        };
        let h = run.length();
        let [roof, soffit, timber] = [s.roof, s.soffit, s.timber].map(|s| self.skin(s));
        for u in s.at.centers(self.len) {
            let (u0, u1) = (u - s.w / 2.0, u + s.w / 2.0);
            b.bar(roof, &f, u0, u1, 0.0, h, -DECK, 0.0, skip::FRONT);
            b.rect(soffit, &f, u0, u1, 0.0, h, 0.0);
            if self.d == Detail::Far {
                continue;
            }
            for v in [0.12 * h, 0.86 * h] {
                b.bar(
                    timber,
                    &f,
                    u0,
                    u1,
                    v - 0.09,
                    v + 0.09,
                    JOIST,
                    JOIST + BEAM,
                    0,
                );
            }
            for i in 0..=s.joists {
                let u = u0 + 0.07 + (s.w - 0.14) * i as f32 / s.joists as f32;
                let (a, z) = (u - 0.07, u + 0.07);
                b.bar(timber, &f, a, z, 0.05, h - 0.05, 0.0, JOIST, skip::BACK);
                if s.struts && i % 2 == 1 && self.near() {
                    let from = self.f.at(u, s.wall[0] - 1.1, s.wall[1]);
                    b.tube(timber, from, f.at(u, 0.5 * h, JOIST), 0.08, 0.08, 4, false);
                }
            }
            if let Some(p) = &s.posts {
                self.posts(b, &f, [u0, u1], h, JOIST, p);
            }
        }
    }

    fn posts(&self, b: &mut Builder, f: &Frame, [u0, u1]: [f32; 2], h: f32, d: f32, p: &Posts) {
        let sides = if self.near() { 8 } else { 4 };
        let skin = self.skin(p.finish);
        for (u, side) in [(u0, 1.0), (u1, -1.0)] {
            let foot = u + side * p.inset[0];
            let low = self.ground(foot, p.out);
            let from = self.f.at(foot, low - 0.2, p.out);
            let to = f.at(u + side * p.inset[1], 0.86 * h, d);
            b.tube(skin, from, to, p.r, p.r, sides, false);
            if p.mesh > 0.0 && self.near() {
                // The mesh wraps the pair of posts where two roofs meet.
                let wire = self.c.palette.chain_link;
                let g = self.f.moved(u, low, p.out);
                let (a, z) = if side > 0.0 {
                    (0.0, p.inset[0] + 0.16)
                } else {
                    (-p.inset[0] - 0.16, 0.0)
                };
                for (g, a, z) in [(g, a, z), (g.flipped(), -z, -a)] {
                    b.rect(wire, &g, a, z, 0.3, p.mesh, 0.17);
                }
            }
        }
    }

    pub fn lantern(&self, b: &mut Builder, s: &Lantern) {
        let p = self.c.palette;
        let [w, h] = s.size;
        for u in s.at.centers(self.len) {
            let foot = self.f.at(u, s.v, s.out);
            let up = self.f.up;
            b.tube(
                p.lamp(Lamp::PanelYellow),
                foot,
                foot + up * h,
                w / 2.0,
                w / 2.0,
                8,
                true,
            );
            let cap = self.paint(s.color);
            b.tube(
                cap,
                foot + up * h,
                foot + up * (h + 0.12),
                w * 0.55,
                w * 0.2,
                8,
                true,
            );
            b.tube(
                cap,
                foot + up * h,
                foot + up * (h + s.rod),
                0.02,
                0.02,
                4,
                false,
            );
            if self.d == self.c.finest {
                let at = self.c.origin + foot.as_dvec3();
                let light = Light::point(at, [1.0, 0.72, 0.36], 90.0, 9.0);
                self.c.lights.borrow_mut().push(light);
            }
        }
    }
}
