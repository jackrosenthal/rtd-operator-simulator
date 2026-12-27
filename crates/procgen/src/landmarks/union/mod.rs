//! Denver Union Station: the headhouse, its canopy, and its plaza, as they
//! look since the renovation of 2014.
//!
//! `docs/research/union-station.md` gives the sources of the measurements.
//! Heights count from the plaza's terrace.  On the street front, `u` runs
//! northeast from the building's axis, and `d` runs toward Wynkoop Street.

mod base;
mod bridge;
mod canopy;
mod center;
mod glow;
mod hall;
mod masonry;
mod neighbors;
mod plaza;
mod relief;
mod sides;
mod sign;
mod skins;
mod tracks;
mod trains;
mod wings;

use glam::{DVec2, DVec3, Vec2, Vec3};
use rtd_render::{Light, Lod, kelvin};

use super::Built;
use super::style::Materials;
use crate::clocks::{Clock, Style};
use crate::facades::Detail;
use crate::kit::{Builder, Frame, Skin, rgb};
use crate::palette::Palette;
use crate::stations::plaza::AXIS;
pub(crate) use plaza::solids;
use skins::Skins;
pub(crate) use skins::{PLAZA as PAVING, plaza as paving};

const RIVER: Vec2 = Vec2::new(-0.70509, 0.70911);
const NORTHEAST: Vec2 = Vec2::new(0.70911, 0.70509);
/// Elevation of the plaza's terrace.
const TERRACE: f64 = 1580.9;
/// How far the wall between the piers stands toward Wynkoop Street, and
/// toward the tracks.
const FRONT: f32 = 33.0;
const BACK: f32 = 10.35;

/// What the station's pieces draw with.
struct Work<'a> {
    b: Builder,
    p: &'a Palette,
    k: Skins,
    detail: Detail,
    /// Size of the finest carving, in proportion to the near version's.
    grain: f32,
    /// At night, relative to the landmark until built.
    lights: Vec<Light>,
    /// Relative to the landmark until built.
    clocks: Vec<(Frame, Style)>,
    /// Day of the year.
    day: u32,
    /// Elevation of the finished ground, relative to the landmark.
    ground: &'a dyn Fn(Vec2) -> f32,
}

impl Work<'_> {
    fn near(&self) -> bool {
        self.detail == Detail::Near
    }

    /// Close enough for geometry finer than a few centimeters.
    fn fine(&self) -> bool {
        self.near() && self.grain <= 1.0
    }

    fn middle(&self) -> bool {
        self.detail == Detail::Middle
    }

    fn far(&self) -> bool {
        self.detail == Detail::Far
    }

    /// Size of a carving's cells.
    fn cell(&self, near: f32) -> f32 {
        near * self.grain
    }

    /// Holidays, with colored floodlights and trees.
    fn december(&self) -> bool {
        !(6..330).contains(&self.day)
    }

    /// Season of patios and of the fountain.
    fn warm(&self) -> bool {
        warm(self.day)
    }

    fn level(&self, p: Vec3) -> f32 {
        (self.ground)(p.truncate())
    }

    fn sheet(&self, color: [u8; 4]) -> Skin {
        Skin::new(self.k.cloth.mat, color)
    }

    fn iron(&self, color: u32) -> Skin {
        Skin::new(self.k.iron.mat, rgb(color))
    }

    fn lamp(&mut self, at: Vec3, candela: f32, range: f32) {
        self.glow(at, 2800.0, candela, range);
    }

    fn glow(&mut self, at: Vec3, tone: f32, candela: f32, range: f32) {
        self.lights
            .push(Light::point(at.as_dvec3(), kelvin(tone), candela, range));
    }

    fn spot(&mut self, at: Vec3, target: Vec3, color: [f32; 3], candela: f32, half: f32) {
        let d = target - at;
        self.lights.push(Light::spot(
            at.as_dvec3(),
            d.normalize_or(Vec3::Z),
            color,
            candela,
            d.length() * 1.8,
            half * 0.4,
            half,
        ));
    }
}

fn warm(day: u32) -> bool {
    (115..=290).contains(&day)
}

/// The front toward Wynkoop Street, with the origin on the axis, on the
/// terrace, in the middle of the building's depth.
fn street(origin: DVec3) -> Frame {
    Frame {
        o: (AXIS - origin.truncate()).as_vec2().extend(0.0),
        r: NORTHEAST.extend(0.0),
        up: Vec3::Z,
        n: -RIVER.extend(0.0),
    }
}

fn front(w: &mut Work, f: &Frame) {
    let f = f.moved(0.0, 0.0, FRONT);
    center::build(w, &f, true);
    if w.near() {
        for u in [-16.4, -9.5, -3.0, 3.0, 9.5, 16.4f32] {
            let (d, z) = if u.abs() < 9.0 {
                (0.0, 11.5)
            } else {
                (0.7, 11.0)
            };
            center::lion(w, &f.moved(0.0, 0.0, d), u, z);
        }
    }
}

fn rear(w: &mut Work, f: &Frame) {
    center::build(w, &f.flipped().moved(0.0, 0.0, BACK), false);
}

fn signs(w: &mut Work, f: &Frame) {
    center::lettering(w, &f.moved(0.0, 0.0, FRONT));
    center::lettering(w, &f.flipped().moved(0.0, 0.0, BACK));
}

fn left(w: &mut Work, f: &Frame) {
    sides::build(w, f, -1.0);
}

fn right(w: &mut Work, f: &Frame) {
    sides::build(w, f, 1.0);
}

type Piece = fn(&mut Work, &Frame);

/// Pieces, and the size on screen that each needs for every level but the
/// last two and the first: fine carving, coarse carving, and plain shapes.
/// Pieces without carving have 0 for the first.
const STATION: [(Piece, [f32; 3]); 18] = [
    (front, [0.6, 0.27, 0.09]),
    (rear, [0.6, 0.27, 0.09]),
    (base::build, [0.6, 0.27, 0.09]),
    (canopy::build, [0.6, 0.27, 0.09]),
    (hall::build, [0.45, 0.2, 0.05]),
    (left, [0.6, 0.27, 0.09]),
    (right, [0.6, 0.27, 0.09]),
    (wings::left, [0.6, 0.27, 0.09]),
    (wings::right, [0.6, 0.27, 0.09]),
    (sides::roof, [0.6, 0.27, 0.09]),
    (signs, [0.6, 0.27, 0.09]),
    (plaza::west, [0.0, 0.8, 0.25]),
    (plaza::east, [0.0, 0.8, 0.25]),
    (plaza::front, [0.0, 1.5, 0.4]),
    (tracks::build, [0.0, 0.9, 0.25]),
    (glow::build, [0.0, 1.5, 0.2]),
    (neighbors::southwest, [0.0, 0.5, 0.15]),
    (neighbors::northeast, [0.0, 0.5, 0.15]),
];

const TRAINS: [(Piece, [f32; 3]); 2] = [
    (trains::build, [0.0, 0.45, 0.1]),
    (bridge::build, [0.0, 0.45, 0.1]),
];

/// The train hall's roof and the footbridge if `trains`, or else the station and the plaza.
pub fn build(
    trains: bool,
    origin: DVec3,
    p: &Palette,
    m: &Materials,
    day: u32,
    ground: &dyn Fn(DVec2) -> Option<f32>,
) -> Built {
    let origin = origin.truncate().extend(TERRACE);
    let ground = |p: Vec2| {
        let z = ground(origin.truncate() + p.as_dvec2()).map_or(TERRACE, f64::from);
        (z - origin.z) as f32
    };
    let k = Skins::new(m, warm(day));
    let f = street(origin);
    let pieces: &[_] = if trains { &TRAINS } else { &STATION };
    let (mut lights, mut clocks) = (Vec::new(), Vec::new());
    let pieces = pieces.iter().map(|&(draw, sizes)| {
        let levels = [
            // Ultra from across the plaza, and High only up close.
            (Detail::Near, 0.6, sizes[0] * 2.2),
            (Detail::Near, 1.0, sizes[0]),
            (Detail::Near, 2.2, sizes[1]),
            (Detail::Middle, 4.0, sizes[2]),
            (Detail::Far, 4.0, 0.002),
        ];
        let levels = levels.iter().filter(|l| l.2 > 0.0).enumerate();
        levels
            .map(|(i, &(detail, grain, screen_size))| {
                let mut w = Work {
                    b: Builder::new(),
                    p,
                    k,
                    detail,
                    grain,
                    lights: Vec::new(),
                    clocks: Vec::new(),
                    day,
                    ground: &ground,
                };
                draw(&mut w, &f);
                if i == 0 {
                    lights.append(&mut w.lights);
                    clocks.append(&mut w.clocks);
                }
                Lod {
                    mesh: scaled(w.b, &k),
                    screen_size,
                }
            })
            .collect()
    });
    let pieces = pieces.collect();
    for l in &mut lights {
        l.position += origin;
    }
    Built {
        origin,
        pieces,
        lights,
        always: Vec::new(),
        clocks: Clock::join(origin, clocks),
        shows: Vec::new(),
    }
}

/// Turns texture coordinates from meters into repeats of each image.
fn scaled(b: Builder, k: &Skins) -> rtd_render::MeshData {
    let mut mesh = b.finish();
    let mut done = vec![false; mesh.positions.len()];
    for s in &mesh.sections {
        let scale = k.scale(s.material);
        for &i in &mesh.indices[s.indices.start as usize..s.indices.end as usize] {
            if !std::mem::replace(&mut done[i as usize], true) {
                mesh.uvs[i as usize] *= scale;
            }
        }
    }
    mesh
}
