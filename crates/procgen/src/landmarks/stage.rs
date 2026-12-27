//! What a landmark's code draws with.

use glam::{Vec2, Vec3};
use rtd_render::{Light, Surface, kelvin};

use super::Entry;
use super::massing::{Massing, Part, RoofShape, clip, points};
use super::rock::Relief;
use super::style::{Finish, Materials, hex};
use crate::clocks::Style;
use crate::facades::Detail;
use crate::kit::{self, Builder, Frame, Skin};
use crate::palette::Palette;

/// Most triangles in the version seen from afar.
const FAR_BUDGET: usize = 1500;

pub struct Stage<'a> {
    pub b: Builder,
    pub p: &'a Palette,
    pub m: &'a Materials,
    pub entry: &'a Entry,
    pub massing: &'a Massing,
    pub detail: Detail,
    /// Relative to the landmark until built.
    pub lights: Vec<Light>,
    /// Relative to the landmark until built.
    pub clocks: Vec<(Frame, Style)>,
    /// Steep ground from the elevation model.
    pub relief: Option<&'a Relief>,
    /// The entry's surveyed elevation, relative to the landmark's ground.
    pub datum: f32,
    /// Day of the year.
    pub day: u32,
    ground: &'a dyn Fn(Vec2) -> f32,
}

/// Counterclockwise plan of a box on a vertical frame.
pub fn plan(f: &Frame, [u0, u1]: [f32; 2], [d0, d1]: [f32; 2]) -> [Vec2; 4] {
    [(u0, d1), (u1, d1), (u1, d0), (u0, d0)].map(|(u, d)| f.at(u, 0.0, d).truncate())
}

/// Counterclockwise circle, starting at angle `phase`.
pub fn circle(c: Vec2, r: f32, n: u32, phase: f32) -> Vec<Vec2> {
    (0..n)
        .map(|i| c + Vec2::from_angle(phase + i as f32 / n as f32 * std::f32::consts::TAU) * r)
        .collect()
}

impl<'a> Stage<'a> {
    pub fn new(
        entry: &'a Entry,
        massing: &'a Massing,
        p: &'a Palette,
        m: &'a Materials,
        detail: Detail,
        ground: &'a dyn Fn(Vec2) -> f32,
    ) -> Self {
        let mut b = Builder::new();
        p.tile_images(&mut b);
        Self {
            b,
            p,
            m,
            entry,
            massing,
            detail,
            lights: Vec::new(),
            clocks: Vec::new(),
            relief: None,
            datum: 0.0,
            day: 172,
            ground,
        }
    }

    pub fn near(&self) -> bool {
        self.detail == Detail::Near
    }

    pub fn far(&self) -> bool {
        self.detail == Detail::Far
    }

    /// Terrain height at a plan position, relative to the landmark's ground.
    pub fn ground(&self, p: Vec2) -> f32 {
        (self.ground)(p)
    }

    /// [`Self::ground`] apart from the stage.
    pub fn surface(&self) -> &'a dyn Fn(Vec2) -> f32 {
        self.ground
    }

    pub fn finish(&self, name: &str) -> Finish {
        self.entry.finish.get(name).cloned().unwrap_or_default()
    }

    pub fn tint(&self, s: Surface, color: u32) -> Skin {
        self.m.tint(s, kit::rgb(color))
    }

    /// Gloss paint in any color.
    pub fn paint(&self, color: u32) -> Skin {
        Skin::new(self.p.paint, kit::rgb(color))
    }

    pub fn matte(&self, color: u32) -> Skin {
        Skin::new(self.p.matte, kit::rgb(color))
    }

    /// Sides for a round form of radius `r`.
    pub fn sides(&self, r: f32) -> u32 {
        let near = (10.0 + r * 3.0).clamp(12.0, 64.0);
        let k = match self.detail {
            Detail::Near => 1.0,
            Detail::Middle => 0.55,
            Detail::Far => 0.3,
        };
        ((near * k) as u32).max(6)
    }

    /// Every surveyed volume.
    pub fn massing(&mut self) {
        self.parts(|_| true);
    }

    /// The surveyed volumes that `keep` accepts.  Distant versions keep the
    /// volumes that shape the silhouette.
    pub fn parts(&mut self, keep: impl Fn(&Part) -> bool) {
        let mut parts: Vec<&Part> = self.massing.part.iter().filter(|p| keep(p)).collect();
        let size = |p: &Part| {
            let area = kit::area(&p.outline()).abs();
            (p.top() - p.bottom()) * area.sqrt() + area * 0.3
        };
        match self.detail {
            Detail::Near => {}
            Detail::Middle => parts.retain(|p| size(p) > 12.0),
            Detail::Far => {
                let total: f32 = parts.iter().map(|p| size(p)).fold(0.0, f32::max);
                parts.sort_by(|a, b| size(b).total_cmp(&size(a)));
                parts.retain(|p| size(p) > total * 0.01);
            }
        }
        for part in parts {
            let cost = part.ring.len() / 2 * if part.rise > 0 { 12 } else { 3 };
            if self.far() && self.b.triangle_count() + cost > FAR_BUDGET {
                continue;
            }
            let finish = self
                .entry
                .finish
                .get(&part.finish)
                .cloned()
                .unwrap_or_else(|| Finish {
                    color: part.finish.clone(),
                    ..Finish::default()
                });
            part.draw(&mut self.b, self.p, self.m, &finish, self.detail);
        }
    }

    /// A volume that is not in the survey.
    pub fn volume(&mut self, f: &Finish, ring: &[Vec2], z: [f32; 2], roof: RoofShape, rise: f32) {
        let part = Part::new(ring, z, roof, rise);
        part.draw(&mut self.b, self.p, self.m, f, self.detail);
    }

    /// Lays a skin over the terrain within a ring, `lift` meters up, in
    /// squares of `step` meters.
    pub fn pave(&mut self, skin: Skin, ring: &[Vec2], step: f32, lift: f32) {
        let ground = self.ground;
        self.pave_at(skin, ring, step, |p| ground(p) + lift);
    }

    /// The same, `height` meters above the landmark's ground.
    pub fn pave_at(&mut self, skin: Skin, ring: &[Vec2], step: f32, height: impl Fn(Vec2) -> f32) {
        let step = if self.far() { step * 6.0 } else { step };
        let lo = ring.iter().copied().fold(Vec2::MAX, Vec2::min);
        let hi = ring.iter().copied().fold(Vec2::MIN, Vec2::max);
        let n = ((hi - lo) / step).ceil().as_uvec2().max(glam::UVec2::ONE);
        for x in 0..n.x {
            let a = lo.x + x as f32 * step;
            let strip = clip(&clip(ring, Vec2::X, -a), -Vec2::X, a + step);
            for y in 0..n.y {
                let a = lo.y + y as f32 * step;
                let piece = clip(&clip(&strip, Vec2::Y, -a), -Vec2::Y, a + step);
                if piece.len() < 3 || kit::area(&piece).abs() < 0.02 {
                    continue;
                }
                let poly = kit::polygon(&piece);
                self.b.sloped(skin, &poly, &height, true);
            }
        }
    }

    /// Box between two heights on a frame, `d` meters out.
    pub fn block(&mut self, f: &Finish, at: &Frame, u: [f32; 2], z: [f32; 2], d: [f32; 2]) {
        self.volume(f, &plan(at, u, d), z, RoofShape::Flat, 0.0);
    }

    /// Outline of the `i`th footprint that the landmark replaces.
    pub fn footprint(&self, i: usize) -> Vec<Vec2> {
        self.massing
            .site
            .get(i)
            .map(|s| points(&s.ring))
            .unwrap_or_else(|| {
                let [w, d] = self.entry.size.map(|v| v / 2.0);
                [(-w, -d), (w, -d), (w, d), (-w, d)].map(Vec2::from).into()
            })
    }

    /// Surveyed center line, or an empty path.
    pub fn trace(&self, i: usize) -> Vec<Vec2> {
        self.massing
            .trace
            .get(i)
            .map_or(Vec::new(), |s| points(&s.ring))
    }

    /// The side of a footprint's bounding box that faces a compass bearing:
    /// a frame centered on the ground at that side, half the side's width,
    /// and the depth behind.
    pub fn side(&self, ring: &[Vec2], bearing: f32) -> (Frame, f32, f32) {
        let (c, axis, half) = kit::bounding_box(ring);
        let to = Vec2::from_angle((90.0 - bearing).to_radians());
        let (n, out, along) = [
            (axis, half.x, half.y),
            (-axis, half.x, half.y),
            (axis.perp(), half.y, half.x),
            (-axis.perp(), half.y, half.x),
        ]
        .into_iter()
        .max_by(|a, b| a.0.dot(to).total_cmp(&b.0.dot(to)))
        .unwrap();
        let f = Frame::facing((c + n * out).extend(0.0), n.y.atan2(n.x));
        (f, along, out * 2.0)
    }

    /// The first volume with a finish, for placing details on.
    pub fn part(&self, finish: &str) -> Option<&'a Part> {
        self.massing.part.iter().find(|p| p.finish == finish)
    }

    /// Warm floodlight at `at`, aimed at `target`.
    pub fn floodlight(&mut self, at: Vec3, target: Vec3, candela: f32) {
        let d = target - at;
        self.lights.push(Light::spot(
            at.as_dvec3(),
            d.normalize_or(Vec3::Z),
            kelvin(3200.0),
            candela,
            d.length() * 1.6,
            0.35,
            0.75,
        ));
    }

    pub fn lamp(&mut self, at: Vec3, color: [f32; 3], candela: f32, range: f32) {
        self.lights
            .push(Light::point(at.as_dvec3(), color, candela, range));
    }

    pub fn color(&self, finish: &str) -> kit::Color {
        hex(&self.finish(finish).color)
    }
}
