//! Roofs which break halfway up into a steep and a gentle slope.

use serde::Deserialize;

use super::{Along, Elevation, Finish, Span, Tone};
use crate::facades::{self, Detail, Window};
use crate::kit::{Builder, Frame};
use crate::palette::Glass;

/// A gambrel along the front, with a row of dormers on both long sides.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gambrel {
    #[serde(default)]
    u: Span,
    /// Eaves, break, and ridge.
    v: [f32; 3],
    out: [f32; 2],
    /// Width of the steep slope in the plan.
    run: f32,
    finish: Finish,
    /// Walls of the ends and of the dormers.
    side: Finish,
    dormers: Along,
    /// Width and height of a dormer's window.
    window: [f32; 2],
    trim: Tone,
}

impl Elevation<'_> {
    pub fn gambrel(&self, b: &mut Builder, s: &Gambrel) {
        /// The roof's reach past the walls.
        const OVER: f32 = 0.3;
        let (roof, side) = (self.skin(s.finish), self.skin(s.side));
        let [u0, u1] = s.u.on(self.len);
        let ([low, knee, top], [d0, d1]) = (s.v, s.out);
        let middle = (d0 + d1) / 2.0;
        let line = [
            [d1, low],
            [d1 - s.run, knee],
            [middle, top],
            [d0 + s.run, knee],
            [d0, low],
        ];
        for w in line.windows(2) {
            let ([da, va], [dz, vz]) = (w[0], w[1]);
            b.quad(
                roof,
                [
                    self.f.at(u0 - OVER, va, da),
                    self.f.at(u1 + OVER, va, da),
                    self.f.at(u1 + OVER, vz, dz),
                    self.f.at(u0 - OVER, vz, dz),
                ],
            );
        }
        for (u, flip) in [(u1, true), (u0, false)] {
            let mut p = line.map(|[d, v]| self.f.at(u, v, d));
            if flip {
                p.reverse();
            }
            b.quad(side, [p[0], p[1], p[3], p[4]]);
            b.tri(side, [p[1], p[2], p[3]]);
        }
        if self.d == Detail::Far {
            return;
        }
        let back = Frame {
            o: self.f.at(self.len, 0.0, d0),
            ..self.f.flipped()
        };
        let front = Frame {
            o: self.f.at(0.0, 0.0, d1),
            ..self.f
        };
        for u in s.dormers.centers(self.len) {
            self.dormer(b, s, &front, u);
            self.dormer(b, s, &back, self.len - u);
        }
    }

    /// `f` stands on the eaves.
    fn dormer(&self, b: &mut Builder, s: &Gambrel, f: &Frame, u: f32) {
        const CASING: f32 = 0.16;
        let [w, h] = s.window;
        let [low, knee, _] = s.v;
        let half = w / 2.0 + 0.3;
        let sill = low + 0.35;
        let head = sill + h + CASING;
        let slope = |v: f32| -s.run * ((v - low) / (knee - low)).clamp(0.0, 1.0);
        let face = slope(sill) + 0.05;
        let trim = self.paint(s.trim);
        let at = |u: f32, v: f32, d: f32| f.at(u, v, d);
        let wall = self.skin(s.side);
        b.rect(wall, f, u - half, u + half, sill - 0.2, head, face);
        for (side, turned) in [(half, false), (-half, true)] {
            let x = u + side;
            let mut p = [
                at(x, sill - 0.2, face),
                at(x, head, slope(head)),
                at(x, head, face),
            ];
            if turned {
                p.reverse();
            }
            b.tri(wall, p);
        }
        // The gable, and the roof behind.
        let (eave, peak) = (half + 0.12, head + half * 0.55);
        let out = face + 0.15;
        let corners = [
            at(u - eave, head, out),
            at(u + eave, head, out),
            at(u, peak, out),
        ];
        b.tri(trim, corners);
        let roof = self.skin(s.finish);
        let ridge = at(u, peak, slope(peak) - 0.2);
        let foot = |x: f32| at(u + x, head, slope(head) - 0.2);
        b.quad(roof, [corners[1], foot(eave), ridge, corners[2]]);
        b.quad(roof, [corners[2], ridge, foot(-eave), corners[0]]);
        b.quad(trim, [corners[1], corners[0], foot(-eave), foot(eave)]);
        let r = [u - w / 2.0, u + w / 2.0, sill, sill + h];
        if self.near() {
            for [a, z, v0, v1] in [
                [r[0] - CASING, r[0], sill, r[3]],
                [r[1], r[1] + CASING, sill, r[3]],
                [r[0] - CASING, r[1] + CASING, r[3], head],
                [r[0] - CASING, r[1] + CASING, sill - 0.12, sill],
            ] {
                b.bar(trim, f, a, z, v0, v1, face, face + 0.05, 0);
            }
        }
        let window = Window::new(Glass::Home, s.trim.0, 1, 2);
        facades::window(b, self.c.palette, f, r, face + 0.02, &window, self.d);
    }
}
