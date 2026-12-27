//! Low walls and railings along a line.

use glam::{Vec2, Vec3};
use rtd_render::Surface;
use serde::Deserialize;

use super::super::Site;
use super::foot;
use crate::buildings::fronts::{Finish, Tone};
use crate::kit::Skin;

/// Meters between corners, so that long lines follow the ground.
const STEP: f32 = 2.5;

/// Wall whose middle follows a line.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Wall {
    line: Vec<[f32; 2]>,
    /// From the higher of the grounds beside to the top.
    #[serde(default)]
    height: f32,
    /// Surveyed elevations of the top, instead of `height`: for each point of
    /// the line, or for all.
    #[serde(default)]
    top: Vec<f32>,
    /// Elevation down to which both sides reach, instead of the ground, e.g.,
    /// beside a court which another tile holds.
    foot: Option<f32>,
    #[serde(default = "thick")]
    thick: f32,
    finish: Finish,
    /// Flat stones on top, a little wider than the wall.
    cap: Option<Finish>,
    /// Height of a railing on top.
    rail: Option<f32>,
    /// Whether small bars fill the railing below the top.
    #[serde(default)]
    fret: bool,
    /// Height of a chain-link fence on top.
    link: Option<f32>,
}

fn thick() -> f32 {
    0.45
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rail {
    line: Vec<[f32; 2]>,
    #[serde(default = "waist")]
    height: f32,
    /// Level bars below the top one.
    #[serde(default = "bars")]
    bars: u32,
    #[serde(default = "black")]
    color: Tone,
}

fn waist() -> f32 {
    1.07
}

fn bars() -> u32 {
    2
}

pub(super) fn black() -> Tone {
    "1f2022".to_owned().try_into().unwrap()
}

/// A corner of the line, and the way left along the miter.
struct Joint {
    at: Vec2,
    side: Vec2,
    /// Meters from the start.
    u: f32,
    /// Points of the line passed, with the share of the way to the next.
    k: f32,
}

fn joints(line: &[[f32; 2]]) -> Vec<Joint> {
    let line: Vec<Vec2> = line.iter().copied().map(Vec2::from).collect();
    let mut points: Vec<(Vec2, f32)> = line
        .windows(2)
        .enumerate()
        .flat_map(|(k, w)| {
            let n = (w[0].distance(w[1]) / STEP).ceil().max(1.0) as usize;
            let (a, z) = (w[0], w[1]);
            (0..n).map(move |i| {
                let t = i as f32 / n as f32;
                (a.lerp(z, t), k as f32 + t)
            })
        })
        .collect();
    points.extend(line.last().map(|p| (*p, line.len() as f32 - 1.0)));
    let mut u = 0.0;
    (0..points.len())
        .map(|i| {
            let (at, k) = points[i];
            let before = at - points[i.saturating_sub(1)].0;
            let after = points[(i + 1).min(points.len() - 1)].0 - at;
            u += before.length();
            let (p, q) = (before.normalize_or_zero(), after.normalize_or_zero());
            let along = (p + q).normalize_or(Vec2::X);
            let turn = along.dot(if q == Vec2::ZERO { p } else { q }).max(0.5);
            Joint {
                at,
                side: along.perp() / turn,
                u,
                k,
            }
        })
        .collect()
}

/// Value at a joint's `k` from values for each point of a line, or one for all.
fn along(values: &[f32], k: f32) -> Option<f32> {
    let last = values.len().checked_sub(1)?;
    let i = (k as usize).min(last);
    Some(values[i] + (values[(i + 1).min(last)] - values[i]) * k.fract())
}

fn start(line: &[[f32; 2]]) -> Vec2 {
    line.first().copied().unwrap_or_default().into()
}

impl Wall {
    pub(super) fn pieces(&self) -> impl Iterator<Item = [Vec2; 2]> {
        self.line.windows(2).map(|w| [w[0].into(), w[1].into()])
    }

    pub(super) fn distance(&self, p: Vec2) -> f32 {
        let far = self.pieces().map(|[a, b]| crate::kit::segment(p, a, b).0);
        far.fold(f32::MAX, f32::min)
    }

    pub(super) fn start(&self) -> Vec2 {
        start(&self.line)
    }

    pub(super) fn surveyed(&self) -> bool {
        !self.top.is_empty()
    }

    pub(super) fn fenced(&self) -> bool {
        self.link.is_some()
    }

    /// Pieces with surveyed tops, which stop a bus.
    pub(super) fn solids(&self) -> impl Iterator<Item = ([Vec2; 2], [f32; 2])> {
        let pieces = self.line.windows(2).enumerate();
        pieces.filter_map(|(i, w)| {
            let [a, b] = [i, i + 1].map(|k| along(&self.top, k as f32));
            let z = [a?.min(b?), a?.max(b?)];
            Some((
                [w[0].into(), w[1].into()],
                [self.foot.unwrap_or(z[0] - 1.5), z[1]],
            ))
        })
    }

    pub(super) fn draw(&self, s: &mut Site) {
        /// How far a cap stands out, and the height.
        const LIP: f32 = 0.05;
        const SLAB: f32 = 0.09;
        let half = self.thick / 2.0;
        // Left foot, right foot, and top of the middle.
        let cuts: Vec<(Joint, [f32; 2], f32)> = joints(&self.line)
            .into_iter()
            .map(|j| {
                let level = |z: f32| s.local(Vec3::Z * z).z;
                let ground = [1.0, -1.0].map(|k| {
                    let p = j.at + j.side * k * (half + 0.4);
                    level(self.foot.unwrap_or_else(|| foot(s, p).z))
                });
                let top =
                    along(&self.top, j.k).map_or(ground[0].max(ground[1]) + self.height, level);
                (j, ground.map(|z| z - 0.25), top)
            })
            .collect();
        let origin = s.local(Vec3::ZERO).truncate();
        let palette = &*s.lib.palette;
        let wall = self.finish.skin(palette);
        let cap = self.cap.unwrap_or(self.finish).skin(palette);
        let (lip, slab) = if self.cap.is_some() {
            (LIP, SLAB)
        } else {
            (0.0, 0.0)
        };
        let at = |j: &Joint, side: f32, z: f32| (origin + j.at + j.side * side).extend(z);
        for out in [&mut s.near, &mut s.far] {
            for w in cuts.windows(2) {
                let [(a, fa, ta), (z, fz, tz)] = [&w[0], &w[1]];
                for (i, side) in [half, -half].into_iter().enumerate() {
                    // Ends from left to right as seen from this side.
                    let mut ends = [(z, fz[i], *tz), (a, fa[i], *ta)];
                    if side < 0.0 {
                        ends.reverse();
                    }
                    let [(l, lf, lt), (r, rf, rt)] = ends;
                    let step = if side > 0.0 { -1.0 } else { 1.0 };
                    let uv = |j: &Joint, z: f32| Vec2::new(j.u * step, z);
                    out.quad_uv(
                        wall,
                        [
                            at(l, side, lf),
                            at(r, side, rf),
                            at(r, side, rt - slab),
                            at(l, side, lt - slab),
                        ],
                        [uv(l, lf), uv(r, rf), uv(r, rt - slab), uv(l, lt - slab)],
                    );
                    if self.cap.is_some() {
                        let wide = side + lip * side.signum();
                        let edge = [
                            at(l, wide, lt - slab),
                            at(r, wide, rt - slab),
                            at(r, wide, rt),
                            at(l, wide, lt),
                        ];
                        out.quad(cap, edge);
                    }
                }
                let wide = half + lip;
                let top = [
                    at(a, -wide, *ta),
                    at(z, -wide, *tz),
                    at(z, wide, *tz),
                    at(a, wide, *ta),
                ];
                out.quad(cap, top);
            }
            if start(&self.line).distance(cuts[cuts.len() - 1].0.at) > 0.1 {
                for (cut, side) in [(&cuts[0], half), (&cuts[cuts.len() - 1], -half)] {
                    let (j, feet, top) = cut;
                    let low = feet[0].min(feet[1]);
                    out.quad(
                        wall,
                        [
                            at(j, side, low),
                            at(j, -side, low),
                            at(j, -side, *top),
                            at(j, side, *top),
                        ],
                    );
                }
            }
        }
        let feet: Vec<Vec3> = cuts.iter().map(|(j, _, top)| at(j, 0.0, *top)).collect();
        if let Some(height) = self.link {
            link(s, &feet, height);
        }
        if let Some(height) = self.rail {
            if self.fret {
                fret(s, &feet, height);
            } else {
                rail(s, &feet, height, 1, black());
            }
        }
    }
}

impl Rail {
    pub(super) fn start(&self) -> Vec2 {
        start(&self.line)
    }

    pub(super) fn draw(&self, s: &mut Site) {
        let feet: Vec<Vec3> = joints(&self.line)
            .iter()
            .map(|j| s.local(foot(s, j.at)))
            .collect();
        rail(s, &feet, self.height, self.bars, self.color);
    }
}

/// Fence of upright pickets.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fence {
    line: Vec<[f32; 2]>,
    height: f32,
    /// From the ground to the foot, e.g., for a fence on a curb.
    #[serde(default)]
    up: f32,
}

impl Fence {
    pub(super) fn start(&self) -> Vec2 {
        start(&self.line)
    }

    pub(super) fn draw(&self, s: &mut Site) {
        const EVERY: f32 = 0.13;
        let skin = Skin::new(s.lib.palette.paint, black().0);
        let feet: Vec<Vec3> = joints(&self.line)
            .iter()
            .map(|j| s.local(foot(s, j.at)) + Vec3::Z * self.up)
            .collect();
        rail(s, &feet, self.height, 0, black());
        for w in feet.windows(2) {
            let (a, b) = (w[0], w[1]);
            for z in [0.12, self.height - 0.18] {
                let z = Vec3::Z * z;
                s.near.tube(skin, a + z, b + z, 0.018, 0.018, 4, false);
                s.far.tube(skin, a + z, b + z, 0.018, 0.018, 3, false);
            }
            let n = (a.distance(b) / EVERY).round().max(1.0);
            for i in 1..n as usize {
                let p = a.lerp(b, i as f32 / n);
                let top = p + Vec3::Z * self.height;
                s.near
                    .tube(skin, p + Vec3::Z * 0.05, top, 0.009, 0.009, 3, false);
            }
        }
    }
}

/// Chain-link fence with posts at the feet.
pub(super) fn link(s: &mut Site, feet: &[Vec3], height: f32) {
    /// Meters which one image of the mesh covers.
    const MESH: f32 = 0.4;
    let (mesh, steel) = (s.lib.palette.chain_link, Surface::MetalGalvanized);
    let up = Vec3::Z * height;
    let mut u = 0.0;
    for w in feet.windows(2) {
        let (a, b) = (w[0], w[1]);
        let v = u + a.distance(b) / MESH;
        let uv = [(u, 0.0), (v, 0.0), (v, height / MESH), (u, height / MESH)].map(Vec2::from);
        for out in [&mut s.near, &mut s.far] {
            out.quad_uv(mesh, [a, b, b + up, a + up], uv);
            out.tube(steel, a + up, b + up, 0.022, 0.022, 4, false);
        }
        u = v;
    }
    for p in feet {
        s.near.tube(steel, *p, *p + up, 0.03, 0.03, 6, false);
    }
}

/// Low railing whose upper half is a row of small squares.
pub(super) fn fret(s: &mut Site, feet: &[Vec3], height: f32) {
    let skin = Skin::new(s.lib.palette.paint, black().0);
    let square = (height * 0.45).min(0.16);
    let [low, high] = [height - square, height].map(|z| Vec3::Z * z);
    for w in feet.windows(2) {
        let (a, b) = (w[0], w[1]);
        for (z, r) in [(low, 0.018), (high, 0.024)] {
            s.near.tube(skin, a + z, b + z, r, r, 5, false);
            s.far.tube(skin, a + z, b + z, r, r, 3, false);
        }
        let n = (a.distance(b) / square).round().max(1.0);
        for i in 1..n as usize {
            let p = a.lerp(b, i as f32 / n);
            s.near.tube(skin, p + low, p + high, 0.012, 0.012, 4, false);
        }
    }
    for p in feet {
        s.near.tube(skin, *p, *p + high, 0.026, 0.026, 6, false);
    }
}

/// Posts at the feet, and level bars between.
pub(super) fn rail(s: &mut Site, feet: &[Vec3], height: f32, bars: u32, Tone(color): Tone) {
    let skin = Skin::new(s.lib.palette.paint, color);
    let up = Vec3::Z * height;
    for w in feet.windows(2) {
        s.near
            .tube(skin, w[0] + up, w[1] + up, 0.026, 0.026, 6, false);
        s.far
            .tube(skin, w[0] + up, w[1] + up, 0.026, 0.026, 3, false);
        for i in 1..=bars {
            let v = up * (i as f32 / (bars + 1) as f32);
            s.near
                .tube(skin, w[0] + v, w[1] + v, 0.016, 0.016, 5, false);
        }
    }
    for p in feet {
        let low = *p - Vec3::Z * 0.1;
        s.near.tube(skin, low, *p + up, 0.026, 0.026, 6, false);
    }
}
