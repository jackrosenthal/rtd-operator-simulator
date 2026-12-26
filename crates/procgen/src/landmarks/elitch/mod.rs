//! Elitch Gardens beside the Central Platte Valley light rail line.
//!
//! Heights count from [`DATUM`], and plan positions from each landmark's
//! position in the catalog.  `docs/research/elitch-gardens.md` gives the
//! sources.

mod grounds;
mod rides;
mod season;
mod steel;
mod track;
mod water;
mod wood;

use glam::{DVec2, Vec2, Vec3};
use rtd_render::{Bounds, Light, Lod};

pub use season::program;

use super::show::{Motion, Program, Show, Stays};
use super::{Built, Entry, Glow, Massing, Materials, Stage};
use crate::facades::Detail;
use crate::palette::Palette;

/// Elevation of the midway.
const DATUM: f64 = 1582.5;
/// The renderer compares the radius over the distance, times this, with a
/// level's screen size.
const ZOOM: f32 = 1.8;
const BOTH: &[Program] = &[Program::Summer, Program::Holidays];
const SUMMER: &[Program] = &[Program::Summer];
const HOLIDAYS: &[Program] = &[Program::Holidays];

/// Meters from the camera at which the near and middle levels end.
type Reach = [f32; 2];

struct Park<'a> {
    entry: &'a Entry,
    massing: &'a Massing,
    p: &'a Palette,
    m: &'a Materials,
    ground: &'a dyn Fn(Vec2) -> f32,
    /// Whether the pools hold water.
    wet: bool,
    pieces: Vec<Vec<Lod>>,
    shows: Vec<Show>,
}

impl Park<'_> {
    /// World plan coordinates, relative to the landmark.
    fn at(&self, x: f32, y: f32) -> Vec2 {
        (DVec2::new(x as f64, y as f64) - self.entry.plan()).as_vec2()
    }

    fn on(&self, x: f32, y: f32) -> Vec3 {
        let p = self.at(x, y);
        p.extend((self.ground)(p))
    }

    fn lods(&self, reach: Reach, draw: impl Fn(&mut Stage)) -> Vec<Lod> {
        let details = [Detail::Near, Detail::Middle, Detail::Far];
        let meshes = details.map(|detail| {
            let (p, m) = (self.p, self.m);
            let mut s = Stage::new(self.entry, self.massing, p, m, detail, self.ground);
            draw(&mut s);
            s.b.finish()
        });
        let bounds = meshes
            .iter()
            .fold(Bounds::EMPTY, |b, m| b.union(m.bounds()));
        let size = |d: f32| bounds.radius() * ZOOM / d.max(bounds.radius() * 1.05);
        let sizes = [size(reach[0]), size(reach[1]), 0.0];
        meshes
            .into_iter()
            .zip(sizes)
            .map(|(mesh, screen_size)| Lod { mesh, screen_size })
            .collect()
    }

    fn piece(&mut self, reach: Reach, draw: impl Fn(&mut Stage)) {
        let lods = self.lods(reach, draw);
        if lods[0].mesh.indices.is_empty() {
            return;
        }
        self.pieces.push(lods);
    }

    /// A part that moves, with one copy for each phase.
    fn show(
        &mut self,
        programs: &'static [Program],
        reach: Reach,
        motion: Motion,
        phases: Vec<f32>,
        draw: impl Fn(&mut Stage),
    ) {
        let lods = self.lods(reach, draw);
        self.shows.push(Show {
            lods,
            motion,
            phases,
            programs,
            stays: Stays::Always,
            lights: Vec::new(),
        });
    }

    /// Lamps which burn while the park is open after dark.
    fn glow(
        &mut self,
        programs: &'static [Program],
        reach: Reach,
        lights: Vec<Light>,
        draw: impl Fn(&mut Stage),
    ) {
        self.show(programs, reach, Motion::Still, vec![0.0], draw);
        let show = self.shows.last_mut().unwrap();
        (show.stays, show.lights) = (Stays::Lit, lights);
    }
}

pub(super) fn build(
    entry: &Entry,
    massing: &Massing,
    p: &Palette,
    m: &Materials,
    day: u32,
    ground: &dyn Fn(DVec2) -> Option<f32>,
) -> Built {
    let at = entry.plan();
    let level = |q: Vec2| ground(at + q.as_dvec2()).map_or(0.0, |g| g - DATUM as f32);
    let mut park = Park {
        entry,
        massing,
        p,
        m,
        ground: &level,
        // Memorial Day weekend through Labor Day.
        wet: (143..=250).contains(&day),
        pieces: Vec::new(),
        shows: Vec::new(),
    };
    match entry.id.as_str() {
        "elitch-coaster" => wood::twister(&mut park),
        "elitch-mind-eraser" => steel::mind_eraser(&mut park),
        "elitch-boomerang" => steel::boomerang(&mut park),
        "elitch-sidewinder" => steel::sidewinder(&mut park),
        "elitch-half-pipe" => steel::half_pipe(&mut park),
        "elitch-brain-drain" => steel::brain_drain(&mut park),
        "elitch-doom" => rides::tower_of_doom(&mut park),
        "elitch-tower" => rides::observation_tower(&mut park),
        "elitch-flyer" => rides::star_flyer(&mut park),
        "elitch-wheel" => rides::big_wheel(&mut park),
        "elitch-xlr8r" => rides::xlr8r(&mut park),
        "elitch-sling-shot" => rides::sling_shot(&mut park),
        "elitch-water" => water::island_kingdom(&mut park),
        _ => grounds::park(&mut park),
    }
    let origin = at.extend(DATUM);
    for l in park.shows.iter_mut().flat_map(|s| &mut s.lights) {
        l.position += origin;
    }
    Built {
        origin,
        pieces: park.pieces,
        lights: Vec::new(),
        always: Vec::new(),
        clocks: Vec::new(),
        shows: park.shows,
    }
}

/// Aircraft warning lamp.
fn beacon(s: &mut Stage, at: Vec3) {
    let r = if s.near() { 0.3 } else { 0.5 };
    s.b.sphere(s.m.glow(Glow::Beacon), at, r, 6);
}

/// Straight member with four sides near by and three from afar.
fn strut(s: &mut Stage, color: crate::kit::Skin, a: Vec3, b: Vec3, r: f32) {
    let sides = if s.near() { 5 } else { 3 };
    s.b.tube(color, a, b, r, r, sides, false);
}
