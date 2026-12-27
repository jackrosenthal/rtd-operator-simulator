//! Stairs, piers, wall lamps, and the girders of a bridge for a path, at
//! surveyed elevations.

use glam::{DVec2, Vec2, Vec3};
use rtd_render::{Light, kelvin};
use serde::Deserialize;

use super::super::{Item, Site, lamp_post};
use super::edges;
use crate::buildings::fronts::{Finish, Tone};
use crate::kit::{Builder, Frame, Skin};
use crate::letters;
use crate::palette::{Font, Lamp};

/// Flights and landings between rows, from the top down.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stair {
    /// Left and right ends of a row, as seen on the way down.
    rows: Vec<[[f32; 2]; 2]>,
    /// Steps from each row to the next, or 0 for a landing.
    steps: Vec<u32>,
    /// Elevations of the first row and the last.
    z: [f32; 2],
    finish: Finish,
    /// Width of a low wall along both sides.
    #[serde(default)]
    curb: f32,
    /// Height of handrails along both sides.
    rail: Option<f32>,
}

impl Stair {
    pub(super) fn start(&self) -> Vec2 {
        self.rows[0][0].into()
    }

    /// Rows with elevations.
    fn cuts(&self, s: &Site) -> Vec<[Vec3; 2]> {
        let count = self.steps.iter().sum::<u32>().max(1) as f32;
        let mut passed = 0;
        let steps = self.steps.iter().copied().chain([0]);
        let rows = self.rows.iter().zip(steps);
        rows.map(|(row, n)| {
            let z = self.z[0] + (self.z[1] - self.z[0]) * passed as f32 / count;
            passed += n;
            row.map(|p| s.local(Vec2::from(p).extend(z)))
        })
        .collect()
    }

    pub(super) fn draw(&self, s: &mut Site) {
        /// Height of the low walls over the edges of the steps.
        const PROUD: f32 = 0.06;
        /// How far the walls reach down below the steps.
        const DEEP: f32 = 0.7;
        let cuts = self.cuts(s);
        let skin = self.finish.skin(&s.lib.palette);
        let riser = skin.shaded(0.82);
        for (fine, out) in [(true, &mut s.near), (false, &mut s.far)] {
            for (w, &n) in cuts.windows(2).zip(&self.steps) {
                let ([l0, r0], [l1, r1]) = (w[0], w[1]);
                // Distant flights are ramps.
                let n = if fine { n } else { 0 };
                if n == 0 {
                    out.quad(skin, [l0, r0, r1, l1]);
                    continue;
                }
                let drop = (l0.z - l1.z) / n as f32;
                for i in 0..n {
                    let [a, b] = [i, i + 1].map(|i| i as f32 / n as f32);
                    let high = l0.z - drop * i as f32;
                    let row = |t: f32, z: f32| [l0.lerp(l1, t).with_z(z), r0.lerp(r1, t).with_z(z)];
                    let ([l, r], [lo, ro]) = (row(a, high), row(a, high - drop));
                    let [le, re] = row(b, high - drop);
                    out.quad(riser, [ro, lo, l, r]);
                    out.quad(skin, [lo, ro, re, le]);
                }
            }
            if self.curb > 0.0 {
                for w in cuts.windows(2) {
                    for side in [0, 1] {
                        let out_ = |c: &[Vec3; 2]| {
                            let way = (c[side] - c[1 - side]).with_z(0.0).normalize_or_zero();
                            c[side] + way * self.curb
                        };
                        let up = Vec3::Z * PROUD;
                        let (a, z) = (w[0][side] + up, w[1][side] + up);
                        let (c, d) = (out_(&w[0]) + up, out_(&w[1]) + up);
                        let down = Vec3::Z * DEEP;
                        let faces = [
                            [a, z, d, c],
                            [a - down, z - down, z, a],
                            [d - down, c - down, c, d],
                        ];
                        for mut q in faces {
                            if side == 1 {
                                q.reverse();
                            }
                            out.quad(skin, q);
                        }
                    }
                }
            }
        }
        if let Some(height) = self.rail {
            for side in [0, 1] {
                let feet: Vec<Vec3> = cuts
                    .iter()
                    .map(|c| c[side].lerp(c[1 - side], 0.02) + Vec3::Z * PROUD)
                    .collect();
                edges::rail(s, &feet, height, 1, edges::black());
            }
        }
    }
}

/// Square posts of masonry.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Piers {
    /// East, north, and the elevation of the top.
    at: Vec<[f32; 3]>,
    /// Elevation of the foot.
    foot: f32,
    wide: f32,
    /// Compass heading of a side, and of the arm of a lamp.
    heading: f32,
    finish: Finish,
    cap: Finish,
    /// Whether a lamp with a cone stands on top.
    #[serde(default)]
    lamp: bool,
}

impl Piers {
    pub(super) fn draw(&self, s: &mut Site, here: impl Fn(Vec2) -> bool) {
        /// How far the cap stands out, and the height.
        const LIP: f32 = 0.06;
        const SLAB: f32 = 0.16;
        let palette = s.lib.palette.clone();
        let (wall, cap) = (self.finish.skin(&palette), self.cap.skin(&palette));
        let heading = (90.0 - self.heading).to_radians();
        let half = self.wide / 2.0;
        for &[x, y, top] in self.at.iter().filter(|p| here(Vec2::new(p[0], p[1]))) {
            let foot = s.local(Vec3::new(x, y, self.foot));
            let f = Frame::facing(foot, heading);
            let high = top - self.foot;
            let edge = half + LIP;
            for out in [&mut s.near, &mut s.far] {
                out.bar(wall, &f, -half, half, 0.0, high - SLAB, -half, half, 0);
                let (u, v) = ([-edge, edge], [high - SLAB, high]);
                out.bar(cap, &f, u[0], u[1], v[0], v[1] - 0.04, -edge, edge, 0);
                out.block(cap, &f, u, v, u, 0.04);
            }
            if self.lamp {
                lamp_post(s, Item::Cone, Vec3::new(x, y, top), heading);
            }
        }
    }

    pub(super) fn solids(&self) -> impl Iterator<Item = ([Vec2; 2], [f32; 2])> {
        self.at.iter().map(|&[x, y, top]| {
            let p = Vec2::new(x, y);
            let half = Vec2::X * self.wide / 2.0;
            ([p - half, p + half], [self.foot, top])
        })
    }
}

/// Small white lamps on walls.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sconces {
    /// East, north, and elevation, on the face of the wall.
    at: Vec<[f32; 3]>,
    /// Compass heading away from the wall.
    heading: f32,
}

impl Sconces {
    pub(super) fn draw(&self, s: &mut Site, here: impl Fn(Vec2) -> bool) {
        let palette = s.lib.palette.clone();
        let glow = palette.lamp(Lamp::Warm);
        let case = palette.painted(crate::kit::rgb(0x2a2a2a));
        let heading = (90.0 - self.heading).to_radians();
        for &[x, y, z] in self.at.iter().filter(|p| here(Vec2::new(p[0], p[1]))) {
            let p = Vec3::new(x, y, z);
            let f = Frame::facing(s.local(p), heading);
            s.near.bar(case, &f, -0.1, 0.1, 0.15, 0.2, 0.0, 0.12, 0);
            s.near.bar(glow, &f, -0.08, 0.08, -0.15, 0.15, 0.0, 0.1, 0);
            let at = (p + f.n * 0.25).as_dvec3();
            s.light(Light::point(at, kelvin(3000.0), 45.0, 9.0));
        }
    }
}

/// Deck of a path between two girders with arched soffits.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Span {
    /// Left and right sides of the deck at both ends.
    ends: [[[f32; 2]; 2]; 2],
    /// Elevations of the deck at both ends, and how far the middle is higher.
    deck: [f32; 2],
    #[serde(default)]
    camber: f32,
    /// Depth of the girders at the ends, and in the middle.
    deep: [f32; 2],
    color: Tone,
    paving: Finish,
    /// Height of a railing on the girders.
    rail: f32,
    /// Text on the outside of the left girder, height, width, and color.
    words: Option<(String, f32, f32, Tone)>,
}

impl Span {
    pub(super) fn start(&self) -> Vec2 {
        self.ends[0][0].into()
    }

    /// Whether a place of the map's bridge lies on this one.
    pub(super) fn holds(&self, p: DVec2) -> bool {
        let [a, b] = self.ends.map(|e| Vec2::from(e[0]).midpoint(e[1].into()));
        let past = (b - a).normalize_or_zero() * 6.0;
        crate::kit::segment(p.as_vec2(), a - past, b + past).0 < 5.0
    }

    pub(super) fn draw(&self, s: &mut Site) {
        const PARTS: usize = 12;
        /// Half thickness of a girder, and of the plates at the edges.
        const WEB: f32 = 0.04;
        const PLATE: f32 = 0.15;
        /// Top of the girders over the deck.
        const OVER: f32 = 0.12;
        const SLAB: f32 = 0.22;
        let palette = s.lib.palette.clone();
        let steel = palette.painted(self.color.0);
        let paving = self.paving.skin(&palette);
        let base = s.local(Vec3::ZERO);
        // Left, right, and the depth of the girders there.
        let cuts: Vec<([Vec3; 2], f32)> = (0..=PARTS)
            .map(|i| {
                let t = i as f32 / PARTS as f32;
                let hump = 1.0 - (t * 2.0 - 1.0).powi(2);
                let z = self.deck[0] + (self.deck[1] - self.deck[0]) * t + self.camber * hump;
                let sides = [0, 1].map(|side| {
                    let [a, b] = [0, 1].map(|end| Vec2::from(self.ends[end][side]));
                    base + a.lerp(b, t).extend(z)
                });
                (sides, self.deep[0] + (self.deep[1] - self.deep[0]) * hump)
            })
            .collect();
        let up = Vec3::Z;
        for (fine, out) in [(true, &mut s.near), (false, &mut s.far)] {
            for w in cuts.windows(2) {
                let [(a, da), (b, db)] = [&w[0], &w[1]];
                out.quad(paving, [a[0], a[1], b[1], b[0]]);
                let low = up * SLAB;
                out.shaded(90, |out| {
                    out.quad(steel, [a[1] - low, a[0] - low, b[0] - low, b[1] - low]);
                });
                for side in [0, 1] {
                    let f = Frame::wall(a[side], b[side]);
                    let plate = |out: &mut Builder, wide: f32, low: [f32; 2], high: [f32; 2]| {
                        let at = |p: Vec3, z: f32, d: f32| p + up * z + f.n * d;
                        let (p, q) = (a[side], b[side]);
                        let [l, h] = [low, high];
                        for face in [
                            [
                                at(p, l[0], wide),
                                at(q, l[1], wide),
                                at(q, h[1], wide),
                                at(p, h[0], wide),
                            ],
                            [
                                at(q, l[1], -wide),
                                at(p, l[0], -wide),
                                at(p, h[0], -wide),
                                at(q, h[1], -wide),
                            ],
                            [
                                at(p, h[0], wide),
                                at(q, h[1], wide),
                                at(q, h[1], -wide),
                                at(p, h[0], -wide),
                            ],
                            [
                                at(p, l[0], -wide),
                                at(q, l[1], -wide),
                                at(q, l[1], wide),
                                at(p, l[0], wide),
                            ],
                        ] {
                            out.quad(steel, face);
                        }
                    };
                    let foot = [OVER - da, OVER - db];
                    plate(out, WEB, foot, [OVER; 2]);
                    if fine {
                        plate(out, PLATE, foot, foot.map(|z| z + 0.04));
                        plate(out, PLATE, [OVER - 0.04; 2], [OVER; 2]);
                    }
                }
            }
        }
        for side in [0, 1] {
            let feet: Vec<Vec3> = cuts.iter().map(|c| c.0[side] + up * OVER).collect();
            edges::rail(s, &feet, self.rail, 3, self.color);
        }
        if let Some((text, high, wide, color)) = &self.words {
            // The left side faces left, so the text runs from the far end.
            let half = PARTS / 2;
            let (middle, deep) = &cuts[half];
            let f = Frame::wall(cuts[half + 1].0[0], cuts[half - 1].0[0]);
            let f = Frame { o: middle[0], ..f }.moved(0.0, OVER - deep / 2.0 - high / 2.0, WEB);
            let skin = Skin::new(palette.paint, color.0);
            let u = [-wide / 2.0, wide / 2.0];
            letters::raised(
                &mut s.near,
                [skin; 2],
                &f,
                (Font::Sans, *high),
                u,
                [0.0, 0.04],
                text,
            );
        }
    }
}
