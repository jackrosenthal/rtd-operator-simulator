//! Paving, beds, trees, and furniture of known places, from `assets/grounds`.
//!
//! Outlines and places are meters east and north of Union Station, sizes are
//! meters, and headings are compass degrees.

mod canopy;
mod edges;
mod steps;
mod stones;
mod underpass;

use std::sync::LazyLock;

use glam::{DVec2, Vec2, Vec3, Vec4};
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::{Prop, PropKind};
use rtd_render::{MaterialId, MeshData, Surface};
use rtd_world::surface::{Level, Sheet, Triangle};
use rtd_world::{Obstacle, ObstacleKind};
use rustc_hash::FxHashMap;
use serde::Deserialize;

use super::growth::sprout;
use super::plaza::{Animal, Kiosk};
use super::{Item, Site, lamp_post, pearl, plant, plaza};
use crate::buildings::fronts::{Finish, split, tint};
use crate::drape::{Corner, Drape};
use crate::kit::{
    Builder, Color, Rng, Skin, area, contains, inset, polygon, rgb, segment, triangulate,
};
use crate::paint::GroundMaterials;
use crate::palette::Palette;
use crate::stations::freeride::paving::{street, walk};
use crate::trees::Species;
use crate::trees::undergrowth::Growth;

static KNOWN: LazyLock<Vec<Place>> = LazyLock::new(|| {
    let files: Vec<File> = rtd_core::assets::load_all("grounds/").expect("bundled grounds parse");
    files.into_iter().flat_map(|f| f.place).collect()
});

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    place: Vec<Place>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct Place {
    name: String,
    /// What the shapes and colors come from.
    evidence: String,
    sources: Vec<String>,
    /// Where the map's trees and furniture give way.
    #[serde(default)]
    clear: Vec<Outline>,
    /// Later entries cover earlier ones.
    #[serde(default)]
    paving: Vec<Paving>,
    #[serde(default)]
    bed: Vec<Bed>,
    #[serde(default)]
    tree: Vec<Trees>,
    #[serde(default)]
    piece: Vec<Pieces>,
    /// East, north, and the heading of a car which drove in, for the middle of
    /// each stall along a street.
    #[serde(default)]
    stalls: Vec<[f32; 3]>,
    /// Lines of railings on a low curb between stone posts.
    #[serde(default)]
    railing: Vec<Vec<[f32; 2]>>,
    /// Lines of the balustrade of a bridge.
    #[serde(default)]
    balustrade: Vec<Vec<[f32; 2]>>,
    /// Points in the map's buildings which pieces replace.
    #[serde(default)]
    gone: Vec<[f32; 2]>,
    #[serde(default)]
    wall: Vec<edges::Wall>,
    #[serde(default)]
    rail: Vec<edges::Rail>,
    #[serde(default)]
    underpass: Vec<underpass::Underpass>,
    #[serde(default)]
    span: Vec<steps::Span>,
    #[serde(default)]
    stair: Vec<steps::Stair>,
    #[serde(default)]
    pier: Vec<steps::Piers>,
    #[serde(default)]
    sconce: Vec<steps::Sconces>,
    #[serde(default)]
    canopy: Vec<canopy::Canopy>,
    #[serde(default)]
    fence: Vec<edges::Fence>,
    #[serde(default)]
    boulder: Vec<stones::Boulders>,
}

/// Counterclockwise ring, whichever way the file goes around.
#[derive(Debug, Deserialize)]
#[serde(from = "Vec<[f32; 2]>")]
struct Outline {
    ring: Vec<Vec2>,
    low: Vec2,
    high: Vec2,
}

impl From<Vec<[f32; 2]>> for Outline {
    fn from(points: Vec<[f32; 2]>) -> Self {
        let mut ring: Vec<Vec2> = points.into_iter().map(Vec2::from).collect();
        let base = ring.first().copied().unwrap_or_default();
        let near: Vec<Vec2> = ring.iter().map(|p| *p - base).collect();
        if area(&near) < 0.0 {
            ring.reverse();
        }
        Self {
            low: ring.iter().copied().fold(Vec2::MAX, Vec2::min),
            high: ring.iter().copied().fold(Vec2::MIN, Vec2::max),
            ring,
        }
    }
}

impl Outline {
    fn contains(&self, p: Vec2) -> bool {
        p.cmpge(self.low).all() && p.cmple(self.high).all() && contains(&self.ring, p)
    }
}

/// Paves `outline`, or a strip `wide` meters wide along `line`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Paving {
    #[serde(default)]
    outline: Vec<Outline>,
    #[serde(default)]
    line: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    wide: f32,
    finish: Pattern,
    /// Direction of the long sides of the pavers.
    #[serde(default)]
    heading: f32,
    /// Whether to pave streets as well as walks.
    #[serde(default)]
    street: bool,
    /// Whether the paving hides the markings of the road.  For Slabs, Running,
    /// Brick, and Paint, which cover each other in this order.
    #[serde(default)]
    over: bool,
}

/// Paving and the color which the ground should have, e.g.,
/// `"Running 9a5a48"`.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(try_from = "String")]
struct Pattern {
    material: fn(&GroundMaterials) -> MaterialId,
    /// Of the same ground inside a wall.
    surface: Surface,
    /// Meters per repeat of an image; other materials ignore this.
    repeat: f64,
    tint: Color,
}

impl TryFrom<String> for Pattern {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        type Of = fn(&GroundMaterials) -> MaterialId;
        let (name, color) = split(&s)?;
        // A pattern covers those above, whatever the order in the file.
        let (material, surface, repeat): (Of, _, _) = match name {
            "Slabs" => (|m| m.pad, Surface::ConcreteRoad, 1.0),
            "Running" => (|m| m.unit, Surface::Pavers, 2.4),
            // Pavers of 0.2 m by 0.1 m.
            "Brick" => (|m| m.unit, Surface::Pavers, 1.6),
            "Herringbone" => (|m| m.herringbone, Surface::Pavers, 1.6),
            "Smooth" => (|m| m.smooth, Surface::Sidewalk, 1.0),
            "Turf" => (|m| m.turf, Surface::Grass, 1.0),
            "Mulch" => (|m| m.soil, Surface::Mulch, 1.0),
            "Pebbles" => (|m| m.pebbles, Surface::Gravel, 1.0),
            "Paint" => (|m| m.white, Surface::RoadPaint, 1.0),
            _ => return Err(format!("no paving {name}")),
        };
        let average = match name {
            "Running" | "Brick" | "Herringbone" => 0xd6d6d6,
            _ => surface.average(),
        };
        Ok(Self {
            material,
            surface,
            repeat,
            tint: tint(color, average),
        })
    }
}

/// Planting inside a wall, or level with the ground without a height.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bed {
    outline: Outline,
    #[serde(default)]
    height: f32,
    #[serde(default = "thick")]
    thick: f32,
    wall: Option<Finish>,
    /// The wall's finish covers the top otherwise.
    cap: Option<Finish>,
    #[serde(default = "soil")]
    soil: Pattern,
    /// Whether the soil reaches the top of the wall, e.g., for the paving of a
    /// curb extension.
    #[serde(default)]
    flush: bool,
    #[serde(default)]
    plants: Vec<Plants>,
    /// Whether low hoops stand around the plants.
    #[serde(default)]
    hoops: bool,
}

fn thick() -> f32 {
    0.3
}

fn soil() -> Pattern {
    "Mulch 5a4636".to_owned().try_into().unwrap()
}

/// Plants about `every` meters apart.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plants {
    kind: Plant,
    every: f32,
    #[serde(default = "one")]
    size: f32,
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(try_from = "String")]
struct Plant(Growth);

impl TryFrom<String> for Plant {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        Ok(Self(match s.as_str() {
            "Brush" => Growth::Brush,
            "Juniper" => Growth::Juniper,
            "Reed" => Growth::Reed,
            "Prairie" => Growth::Prairie,
            "Privet" => Growth::Privet,
            _ => return Err(format!("no plant {s}")),
        }))
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Trees {
    species: Kind,
    /// East, north, and height of the tree.
    at: Vec<[f32; 3]>,
    /// Width of the crown, compared with the species.
    #[serde(default = "one")]
    spread: f32,
    /// Height of the soil over the ground.
    #[serde(default)]
    up: f32,
    /// Whether the walk opens around the trunk.
    #[serde(default)]
    well: bool,
    /// Whether lights wrap the trunks during the holidays.
    #[serde(default)]
    lit: bool,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(try_from = "String")]
struct Kind(Species);

impl TryFrom<String> for Kind {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        let kind = Species::ALL.into_iter().find(|k| format!("{k:?}") == s);
        kind.map(Self).ok_or(format!("no species {s}"))
    }
}

/// Lamps, benches, bins, racks, and other models.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pieces {
    style: Style,
    /// East, north, and the heading of the front.
    at: Vec<[f32; 3]>,
    #[serde(default)]
    up: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(try_from = "String")]
struct Style(Item);

impl TryFrom<String> for Style {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        Ok(Self(match s.as_str() {
            "Acorn" => Item::Acorn,
            "Beaver" => Item::Animal(Animal::Beaver),
            "Frog" => Item::Animal(Animal::Frog),
            "Pylon" => Item::Pylon,
            "Pyramid" => Item::Pyramid,
            "Rabbit" => Item::Animal(Animal::Rabbit),
            "Snail" => Item::Animal(Animal::Snail),
            "Elk" => Item::Elk,
            "Fountain" => Item::Fountain,
            "Blue Kiosk" => Item::Kiosk(Kiosk::Blue),
            "Red Kiosk" => Item::Kiosk(Kiosk::Red),
            "Long Kiosk" => Item::Kiosk(Kiosk::Long),
            "Small Kiosk" => Item::Kiosk(Kiosk::Six),
            "Monolith" => Item::Monolith,
            "City Flag" => Item::Pole { nation: false },
            "US Flag" => Item::Pole { nation: true },
            "Soldier" => Item::Soldier,
            "Stele" => Item::Stele,
            "Bandshell" => Item::Bandshell,
            "Banner Column" => Item::Column {
                tall: false,
                pots: false,
            },
            "Bell Banner" => Item::Bell { banner: true },
            "Bell" => Item::Bell { banner: false },
            "Banner Pole" => Item::BannerPole,
            "Bench" => Item::Bench,
            "Bike Hoop" => Item::BikeHoop,
            "Bike Rack" => Item::BikeRack,
            "Bins" => Item::Bins,
            "Bison" => Item::Bison,
            "Bollard" => Item::Bollard,
            "Box Planter" => Item::BoxPlanter,
            "Campus Shelter" => Item::ShelterHip,
            "Cone Lamp" => Item::Cone,
            "Dark Urn" => Item::Urn { dark: true },
            "Five Globes" => Item::Globes { banners: false },
            "Three Globes" => Item::Globes { banners: true },
            "Flagpole" => Item::Flagpole,
            "Garland" => Item::Garland,
            "Yellow Post" => Item::MedianPost,
            "Globe" => Item::Globe,
            "Green Bin" => Item::Bin { blue: false },
            "Plank" => Item::Plank,
            "Post Globe" => Item::SingleGlobe,
            "Post Top" => Item::PostTop,
            "Pot Column" => Item::Column {
                tall: true,
                pots: true,
            },
            "Posters" => Item::Posters,
            "Shoebox" => Item::Shoebox,
            "Slat Chair" => Item::SlatChair,
            "Slat Bench" => Item::Slats { back: true },
            "Slat Bin" => Item::SlatBin,
            "Slat Seat" => Item::Slats { back: false },
            "Stair Vault" => Item::StairVault,
            "Stop Sign All Way" => Item::StopSign { all_way: true },
            "Stop Sign" => Item::StopSign { all_way: false },
            "Street Clock" => Item::StreetClock,
            "Box Clock" => Item::BoxClock,
            "Trash Can" => Item::TrashCan,
            "Tall Column" => Item::Column {
                tall: true,
                pots: false,
            },
            "Tree Guard" => Item::Guard,
            "Tub" => Item::Tub,
            "Urn" => Item::Urn { dark: false },
            "Swept Lamp" => Item::Swept { pair: false },
            "Tulip Lamp" => Item::Tulip,
            "Wheel Stop" => Item::WheelStop,
            _ => return Err(format!("no style {s}")),
        }))
    }
}

/// Whether a place's list stands for a tree or a piece of furniture on the map.
pub(super) fn replaces(p: &Prop) -> bool {
    let furniture = matches!(
        p.kind,
        PropKind::Tree { .. }
            | PropKind::StreetLight
            | PropKind::Bench
            | PropKind::TrashCan
            | PropKind::PowerPole
            | PropKind::Bollard
            | PropKind::Flagpole
            | PropKind::BikeRack
            | PropKind::BusShelter
    );
    let at = Vec2::new(p.pos[0], p.pos[1]);
    furniture && KNOWN.iter().flat_map(|k| &k.clear).any(|o| o.contains(at))
}

/// Whether a known roof or shelter stands for a shelter of the map.
pub(crate) fn shelters(p: &Prop) -> bool {
    /// Between two surveys of one shelter.
    const OFF: f32 = 2.5;
    let at = Vec2::new(p.pos[0], p.pos[1]);
    KNOWN.iter().any(|k| {
        let mut pieces = k.piece.iter().filter(|p| p.style.0 == Item::ShelterHip);
        pieces.any(|p| {
            p.at.iter()
                .any(|q| at.distance(Vec2::new(q[0], q[1])) < OFF)
        }) || k.canopy.iter().any(|c| c.covers(at, OFF))
    })
}

/// Whether a piece replaces the building of the map around an outline.
pub(crate) fn stands_for(outline: &[Vec2]) -> bool {
    let gone = KNOWN.iter().flat_map(|k| &k.gone);
    gone.copied().any(|p| contains(outline, p.into()))
}

fn street_paving() -> impl Iterator<Item = &'static Outline> {
    let paving = KNOWN.iter().flat_map(|k| &k.paving).filter(|p| p.street);
    paving.flat_map(|p| &p.outline)
}

/// Whether known paving crosses the street along a crosswalk of the map.
pub(crate) fn crosses([a, z]: [DVec2; 2]) -> bool {
    street_paving().any(|o| {
        let along = (1..8).map(|i| a.lerp(z, f64::from(i) / 8.0).as_vec2());
        along.into_iter().any(|p| o.contains(p))
    })
}

/// Whether a strip of known paving stands for a crosswalk of the map.
pub(crate) fn crossing([a, z]: [DVec2; 2]) -> bool {
    /// Paving which is longer covers the street itself.
    const LONGEST: f32 = 35.0;
    // The ends may touch the crossing of the next street.
    let middle = [0.25, 0.375, 0.5, 0.625, 0.75].map(|t| a.lerp(z, t).as_vec2());
    street_paving()
        .filter(|o| o.low.distance(o.high) < LONGEST)
        .any(|o| middle.iter().any(|p| o.contains(*p)))
}

/// Whether a known wall runs beside a whole wall of the map.
pub(super) fn walled(path: &[Vec3]) -> bool {
    let beside = |p: Vec2| {
        KNOWN
            .iter()
            .flat_map(|k| &k.wall)
            .any(|w| w.distance(p) < 2.5)
    };
    let mut points = path.windows(2).flat_map(|w| [w[0], w[0].midpoint(w[1])]);
    points.all(|p| beside(p.truncate())) && path.last().is_some_and(|p| beside(p.truncate()))
}

/// Whether a known wall with a chain-link fence on top stands at a point.
pub(super) fn fenced(p: Vec2) -> bool {
    let mut walls = KNOWN.iter().flat_map(|k| &k.wall);
    walls.any(|w| w.fenced() && w.distance(p) < 0.75)
}

/// Whether a wall with surveyed heights stands for a face of cut ground, which
/// runs along the wall.
pub(crate) fn faces(corners: [DVec2; 3]) -> bool {
    /// Between the outline of a cut and the middle of the wall.
    const OFF: f32 = 0.75;
    /// Cosine of the angle between both.
    const TURN: f32 = 0.85;
    let [a, b, c] = corners.map(DVec2::as_vec2);
    let sides = [b - a, c - b, a - c];
    let run = sides.into_iter().fold(Vec2::ZERO, |long, s| {
        if s.length_squared() > long.length_squared() {
            s
        } else {
            long
        }
    });
    let run = run.normalize_or_zero();
    [a, b, c].into_iter().all(|p| {
        KNOWN.iter().any(|k| {
            let walls = k.wall.iter().filter(|w| w.surveyed());
            let mut pieces = walls
                .flat_map(edges::Wall::pieces)
                .chain(k.underpass.iter().flat_map(underpass::Underpass::faces));
            pieces.any(|[from, to]| {
                segment(p, from, to).0 < OFF
                    && (to - from).normalize_or_zero().dot(run).abs() > TURN
            })
        })
    })
}

/// Outlines of paving and beds, by the tiles which they touch.
static COVERED: LazyLock<FxHashMap<TileId, Vec<&'static Outline>>> = LazyLock::new(|| {
    let mut tiles: FxHashMap<TileId, Vec<_>> = FxHashMap::default();
    for k in KNOWN.iter() {
        let paving = k.paving.iter().flat_map(|p| &p.outline);
        for o in k.bed.iter().map(|b| &b.outline).chain(paving) {
            let [low, high] = [o.low, o.high].map(|p| TileId::containing(p.as_dvec2()));
            for x in low.x..=high.x {
                for y in low.y..=high.y {
                    tiles.entry(TileId { x, y }).or_default().push(o);
                }
            }
        }
    }
    tiles
});

/// Whether paving or a bed covers a place, so that no grass grows there.
pub(crate) fn covers(at: DVec2) -> bool {
    let at = at.as_vec2();
    let near = COVERED.get(&TileId::containing(at.as_dvec2()));
    near.is_some_and(|all| all.iter().any(|o| o.contains(at)))
}

/// Stalls along the streets of the tile: the middle, and radians
/// counterclockwise from east.
pub(crate) fn stalls(tile: TileId) -> impl Iterator<Item = (Vec2, f32)> {
    let all = KNOWN.iter().flat_map(|k| &k.stalls);
    all.map(|&[x, y, heading]| (Vec2::new(x, y), (90.0 - heading).to_radians()))
        .filter(move |(at, _)| TileId::containing(at.as_dvec2()) == tile)
}

/// Whether a model stands for a whole tunnel or bridge of the map.
pub(crate) fn models(s: &Sheet, origin: DVec2) -> bool {
    let all = |holds: &dyn Fn(DVec2) -> bool| {
        let mut points = s.positions.iter().map(|p| origin + p.truncate().as_dvec2());
        points.all(holds)
    };
    KNOWN.iter().any(|k| match s.level {
        Level::Tunnel => k.underpass.iter().any(|u| all(&|p| u.holds(p))),
        Level::Bridge => k.span.iter().any(|b| all(&|p| b.holds(p))),
        Level::Base => false,
    })
}

/// Walls and piers with surveyed heights in the tile.
pub(crate) fn solids(tile: TileId) -> impl Iterator<Item = Obstacle> {
    let all = KNOWN.iter().flat_map(|k| {
        let walls = k.wall.iter().flat_map(edges::Wall::solids);
        let piers = k.pier.iter().flat_map(steps::Piers::solids);
        let boxes = k.underpass.iter().flat_map(underpass::Underpass::solids);
        walls.chain(piers).chain(boxes)
    });
    all.map(|([a, b], z)| Obstacle {
        a: a.as_dvec2(),
        b: b.as_dvec2(),
        radius: 0.2,
        z: (z[0].into(), z[1].into()),
        kind: ObstacleKind::Barrier,
    })
    .filter(move |o| TileId::containing(o.a.midpoint(o.b)) == tile)
}

struct Layer<'a> {
    drape: &'a Drape<'a>,
    out: &'a mut MeshData,
    origin: DVec2,
    m: &'a GroundMaterials,
    over: bool,
}

impl Layer<'_> {
    fn lay(&mut self, ring: &[Vec2], p: Pattern, heading: f32, on: impl Fn(&Triangle) -> bool) {
        // Turns the heading to the image's u.
        let turn = DVec2::from_angle(f64::from(heading - 90.0).to_radians());
        let uv = |at: DVec2| turn.rotate(at) / p.repeat;
        let base = uv(self.origin).floor();
        let near: Vec<Vec2> = ring
            .iter()
            .map(|q| (q.as_dvec2() - self.origin).as_vec2())
            .collect();
        let size = Vec2::splat(TILE_SIZE as f32);
        let low = near.iter().copied().fold(Vec2::MAX, Vec2::min);
        let high = near.iter().copied().fold(Vec2::MIN, Vec2::max);
        if high.cmple(Vec2::ZERO).any() || low.cmpge(size).any() {
            return;
        }
        let color = p.tint.map(|c| f32::from(c) / 255.0);
        let (mut material, mut lift) = ((p.material)(self.m), 0.0015);
        if self.over {
            (material, lift) = (self.m.above(material), 0.0075);
        }
        let (points, corners) = triangulate(&polygon(&near));
        for t in corners.as_chunks::<3>().0 {
            let c = t.map(|i| {
                let q = points[i as usize];
                let at = uv(self.origin + q.as_dvec2()) - base;
                Corner::new(q, at.as_vec2(), color)
            });
            self.drape.polygon(self.out, material, &c, lift, &on);
        }
    }
}

/// Paves the base sheet of the tile at `origin`, either below the markings of
/// the roads or over them.
pub(crate) fn lay(
    drape: &Drape,
    out: &mut MeshData,
    origin: DVec2,
    m: &GroundMaterials,
    over: bool,
) {
    let mut l = Layer {
        drape,
        out,
        origin,
        m,
        over,
    };
    for k in KNOWN.iter() {
        for p in k.paving.iter().filter(|p| p.over == over) {
            let on = |t: &Triangle| walk(t) || p.street && street(t);
            for o in &p.outline {
                l.lay(&o.ring, p.finish, p.heading, on);
            }
            for w in p.line.iter().flat_map(|l| l.windows(2)) {
                let [a, b] = [w[0], w[1]].map(Vec2::from);
                let o = (b - a).normalize_or_zero().perp() * p.wide / 2.0;
                l.lay(&[a - o, b - o, b + o, a + o], p.finish, p.heading, on);
            }
        }
        for b in k.bed.iter().filter(|b| !over && b.height == 0.0) {
            l.lay(&b.outline.ring, b.soil, 0.0, walk);
        }
    }
}

/// Builds what stands on the ground of the tile.
pub(super) fn build(s: &mut Site) {
    let tile = s.input.tile.id;
    let here = |p: Vec2| TileId::containing(p.as_dvec2()) == tile;
    // The lights came on around November 23 in 2024 and 2025.
    let holidays = !(16..328).contains(&s.lib.day);
    for k in KNOWN.iter() {
        for b in &k.bed {
            if here(b.outline.low.midpoint(b.outline.high)) {
                bed(s, b);
            }
        }
        for t in &k.tree {
            for &[x, y, height] in t.at.iter().filter(|p| here(Vec2::new(p[0], p[1]))) {
                let foot = foot(s, Vec2::new(x, y));
                if t.well {
                    s.beds.push(foot.truncate());
                    s.add(Item::TreeBed { long: false }, foot, 0.0);
                }
                let mut r = Rng::at(x, y);
                let up = foot + Vec3::Z * t.up;
                plant(s, up, height, t.spread, t.species.0, &mut r);
                if t.lit && holidays {
                    let girth = t.species.0.girth() * height * t.spread;
                    let i = s.add(Item::TreeLights, up, r.range(0.0, std::f32::consts::TAU));
                    let wide = (girth + 0.015) / pearl::TRUNK;
                    s.out.instances[i].transform.scale = Vec3::new(wide, wide, 1.0);
                    s.out.lamps.push(i);
                }
            }
        }
        for w in k.wall.iter().filter(|w| here(w.start())) {
            w.draw(s);
        }
        for r in k.rail.iter().filter(|r| here(r.start())) {
            r.draw(s);
        }
        for u in k.underpass.iter().filter(|u| here(u.middle())) {
            u.draw(s);
        }
        for b in k.span.iter().filter(|b| here(b.start())) {
            b.draw(s);
        }
        for c in k.canopy.iter().filter(|c| here(c.start())) {
            c.draw(s);
        }
        for f in k.fence.iter().filter(|f| here(f.start())) {
            f.draw(s);
        }
        for t in k.stair.iter().filter(|t| here(t.start())) {
            t.draw(s);
        }
        for p in &k.pier {
            p.draw(s, here);
        }
        for l in &k.sconce {
            l.draw(s, here);
        }
        for b in &k.boulder {
            b.draw(s, here);
        }
        for p in &k.piece {
            if p.style.0 == Item::Garland && !holidays {
                continue;
            }
            for &[x, y, heading] in p.at.iter().filter(|p| here(Vec2::new(p[0], p[1]))) {
                let at = foot(s, Vec2::new(x, y)) + Vec3::Z * p.up;
                let heading = (90.0 - heading).to_radians();
                if p.style.0.lamp().is_some() {
                    lamp_post(s, p.style.0, at, heading);
                } else {
                    s.add(p.style.0, at, heading);
                }
                pearl::wind(s, p.style.0, at, heading);
            }
        }
        type Draw = fn(&mut Builder, &Palette, [Vec3; 2], bool);
        let kinds: [(_, Draw); 2] = [
            (&k.railing, plaza::railing),
            (&k.balustrade, plaza::balustrade),
        ];
        for (lines, draw) in kinds {
            for w in lines.iter().flat_map(|l| l.windows(2)) {
                let ends = [w[0], w[1]].map(Vec2::from);
                if here(ends[0].midpoint(ends[1])) {
                    let ends = ends.map(|p| s.local(foot(s, p)));
                    draw(&mut s.near, &s.lib.palette, ends, true);
                    draw(&mut s.far, &s.lib.palette, ends, false);
                }
            }
        }
    }
}

fn foot(s: &Site, p: Vec2) -> Vec3 {
    let near = crate::buildings::terrain(s.input.tile, p);
    let hit = s.input.surface.at(p.as_dvec2(), near.into(), 6.0);
    p.extend(hit.map_or(near, |h| h.z as f32))
}

fn bed(s: &mut Site, b: &Bed) {
    /// Meters between corners, so that long walls follow the ground.
    const STEP: f32 = 2.5;
    /// From the top of the wall to the soil.
    const SUNK: f32 = 0.08;
    let sunk = if b.flush { 0.0 } else { SUNK };
    let ring = &b.outline.ring;
    if let Some(wall) = b.wall.filter(|_| b.height > 0.0) {
        let outer: Vec<Vec2> = (0..ring.len())
            .flat_map(|i| {
                let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
                let n = (a.distance(z) / STEP).ceil().max(1.0) as usize;
                (0..n).map(move |k| a.lerp(z, k as f32 / n as f32))
            })
            .collect();
        let feet: Vec<Vec3> = outer.iter().map(|p| s.local(foot(s, *p))).collect();
        let flat: Vec<Vec2> = feet.iter().map(|p| p.truncate()).collect();
        let inner = inset(&flat, b.thick);
        let p = &*s.lib.palette;
        let cap = b.cap.unwrap_or(wall).skin(p);
        let (wall, up) = (wall.skin(p), Vec3::Z * b.height);
        let soil = Skin::new(b.soil.surface.into(), b.soil.tint);
        let tops: Vec<f32> = feet.iter().map(|p| p.z + b.height - sunk).collect();
        for out in [&mut s.near, &mut s.far] {
            for (i, a) in feet.iter().enumerate() {
                let j = (i + 1) % feet.len();
                let z = feet[j];
                let down = Vec3::Z * 0.2;
                out.quad(wall, [a - down, z - down, z + up, a + up]);
                let [c, d] = [inner[j].extend(z.z), inner[i].extend(a.z)].map(|p| p + up);
                out.quad(cap, [a + up, z + up, c, d]);
                let deep = Vec3::Z * sunk;
                out.quad(cap, [c - deep, d - deep, d, c]);
            }
            fill(out, soil, &inner, &tops);
            if b.hoops {
                for (i, a) in inner.iter().enumerate() {
                    let j = (i + 1) % inner.len();
                    let ends = [a.extend(tops[i]), inner[j].extend(tops[j])];
                    p.hoops(out, rgb(0x1b1c1d), ends);
                }
            }
        }
    }
    if !s.fine || s.lib.undergrowth <= 0.0 {
        return;
    }
    // Leaves reach past the root.
    let room = if b.height > 0.0 { b.thick } else { 0.0 };
    let up = (b.height - sunk).max(0.0);
    for (i, p) in b.plants.iter().enumerate() {
        let mut r = Rng::new(i as u64 ^ u64::from(ring[0].x.to_bits()) << 8);
        let open = inset(ring, room + 0.3 * p.size);
        let every = p.every / s.lib.undergrowth.clamp(0.25, 1.0).sqrt();
        let n = ((b.outline.high - b.outline.low) / every).ceil().as_uvec2();
        for k in 0..n.x * n.y {
            let jitter = Vec2::new(r.range(-0.3, 0.3), r.range(-0.3, 0.3));
            let cell = Vec2::new((k % n.x) as f32, (k / n.x) as f32) + 0.5;
            let at = b.outline.low + (cell + jitter) * every;
            if contains(&open, at) {
                let at = foot(s, at) + Vec3::Z * up;
                sprout(s, p.kind.0, at, p.size);
            }
        }
    }
}

/// Fills a ring with soil at a height for each corner.
fn fill(b: &mut Builder, skin: Skin, ring: &[Vec2], tops: &[f32]) {
    let (points, corners) = triangulate(&polygon(ring));
    for t in corners.as_chunks::<3>().0 {
        let i = t.map(|i| {
            let (p, top) = (points[i as usize], tops[i as usize]);
            b.vertex(p.extend(top), Vec3::Z, Vec4::X + Vec4::W, p, skin.color)
        });
        b.indices(skin.mat, &i);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_places_parse() {
        assert!(!super::KNOWN.is_empty());
    }
}
