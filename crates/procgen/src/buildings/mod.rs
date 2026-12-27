//! Generic buildings, drawn in the manner of the neighborhood and the era.

pub(crate) mod airport;
mod alley;
mod campus;
mod commercial;
pub mod district;
pub(crate) mod fronts;
mod homes;
mod industrial;
mod lot;
pub(crate) mod pole;
pub(crate) mod skyway;
mod storefront;

use std::borrow::Cow;
use std::cell::RefCell;

use glam::{DVec3, Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{AreaKind, Building, BuildingKind, RoadGraph, Tile};
use rtd_render::{Light, Lod, Surface};
use rtd_world::surface::TileSurface;

use crate::facades::Detail;
use crate::kit::{Builder, Cladding, Frame, Joints, Skin, bounding_box, contains, rgb, ring, skip};
use crate::palette::{Lamp, Palette};
use crate::passage::Passage;
use crate::streets::{Hit, Streets};
use crate::{Placed, TileInput};

pub(crate) use fronts::fells;

use district::District;
use lot::Lot;
use skyway::Skyway;
pub use storefront::Door;

/// What the styles draw with.
pub(crate) struct Ctx<'a> {
    pub palette: &'a Palette,
    pub streets: &'a Streets,
    /// Elevation of the pavement at a world position.
    ground: &'a dyn Fn(Vec2) -> f32,
    tile: &'a Tile,
    surface: &'a TileSurface,
    origin: DVec3,
    /// Finest detail of the tile, which places the lights.
    finest: Detail,
    lights: RefCell<Vec<Light>>,
    always: RefCell<Vec<Light>>,
    doors: RefCell<Vec<Door>>,
}

impl Ctx<'_> {
    /// Tile space from meters east and north of Union Station.
    fn local(&self, p: Vec2) -> Vec2 {
        (p.as_dvec2() - self.origin.truncate()).as_vec2()
    }

    /// Whether a driveway covers a point in tile space.
    fn driveway(&self, p: Vec2) -> bool {
        let p = p + self.origin.truncate().as_vec2();
        self.tile
            .areas
            .iter()
            .filter(|a| a.kind == AreaKind::Driveway)
            .any(|a| contains(&ring(&a.shape.outer), p))
    }

    /// Lamp that shines all around, in tile space.
    pub fn point(&self, at: Vec3, color: [f32; 3], candela: f32, range: f32) {
        let l = Light::point(self.origin + at.as_dvec3(), color, candela, range);
        self.lights.borrow_mut().push(l);
    }

    /// Lamp with a wide, soft beam.
    pub fn spot(&self, at: Vec3, to: Vec3, color: [f32; 3], candela: f32, range: f32) {
        let at = self.origin + at.as_dvec3();
        let l = Light::spot(at, to.normalize(), color, candela, range, 0.5, 1.35);
        self.lights.borrow_mut().push(l);
    }

    /// Light of a lamp against `n`, onto the wall behind.  Lamps which reach
    /// 4 meters or more light only the ground; see [`crate::lamplight`].
    pub fn wash(&self, at: Vec3, n: Vec3, color: [f32; 3], candela: f32) {
        self.spot(at, -n, color, candela, 3.9);
    }

    /// Lamp on the ceiling of a garage or a passage.
    pub fn ceiling(&self, at: Vec3, power: f32) {
        let at = self.origin + at.as_dvec3();
        let l = Light::spot(at, -Vec3::Z, [1.0, 0.95, 0.86], power, 16.0, 0.5, 1.35);
        self.always.borrow_mut().push(l);
    }
}

/// A tile's buildings.
pub struct Built {
    pub meshes: Vec<Placed>,
    /// Shop, porch, and door lamps, which burn after dark.  Beyond `Near`
    /// detail, only shops and the canopies of gas stations have any.
    pub lights: Vec<Light>,
    /// Lamps indoors, which burn by day, too.
    pub always: Vec<Light>,
    /// Doors of shops, at `Near` detail only.
    pub doors: Vec<Door>,
}

/// Meshes per tile edge.  Each carries its levels of detail, so that only the
/// nearest blocks show window frames.
const CHUNKS: usize = 4;
/// Distances in meters at which the detail drops.
pub const NEAR: f32 = 190.0;
pub const MIDDLE: f32 = 900.0;

/// Builds a tile's buildings, except those which a station or a landmark
/// replaces.  `finest` caps the detail, and most of the memory: use
/// `Near` only for tiles within [`NEAR`] meters of the camera.
pub fn build(palette: &Palette, streets: &Streets, input: &TileInput, finest: Detail) -> Built {
    let tile = input.tile;
    let origin = origin(tile);
    let ground = |p: Vec2| pavement(tile, input.surface, p);
    let c = Ctx {
        palette,
        streets,
        ground: &ground,
        tile,
        surface: input.surface,
        origin,
        finest,
        lights: RefCell::default(),
        always: RefCell::default(),
        doors: RefCell::default(),
    };
    let shown = shown(tile, streets);
    let lots = prepare(&shown, tile, input.roads, input.surface, streets);
    let decks = skyway::decks(input.roads, origin, TILE_SIZE as f32);
    let skyways = Skyway::all(&c, &lots, &decks);
    let ways: Vec<_> = lots.iter().map(|l| passage(&c, l)).collect();
    let mut chunks: Vec<Vec<usize>> = (0..CHUNKS * CHUNKS).map(|_| Vec::new()).collect();
    let size = TILE_SIZE as f32 / CHUNKS as f32;
    for (i, l) in lots.iter().enumerate() {
        let k = (l.center / size)
            .floor()
            .clamp(Vec2::ZERO, Vec2::splat(CHUNKS as f32 - 1.0));
        chunks[k.y as usize * CHUNKS + k.x as usize].push(i);
    }
    let mut b = Builder::new();
    palette.prepare(&mut b);
    let meshes = chunks
        .iter()
        .filter(|l| !l.is_empty())
        .map(|chunk| {
            let mut mesh = |d: Detail| {
                for &i in chunk {
                    if let Some(s) = &skyways[i] {
                        s.draw(&c, &mut b, &lots[i], d);
                        continue;
                    }
                    let from = b.vertex_count();
                    draw(&c, &mut b, &lots[i], d);
                    if let Some(p) = ways[i].as_ref().filter(|_| d != Detail::Far) {
                        thread(&c, &mut b, &lots[i], p, from, d);
                    }
                }
                b.take()
            };
            let levels = [Detail::Near, Detail::Middle, Detail::Far];
            let skipped = levels.iter().position(|&d| d == finest).unwrap_or(0);
            let meshes = levels[skipped..].iter().map(|&d| mesh(d)).collect();
            place(meshes, &[NEAR, MIDDLE][skipped..], origin)
        })
        .collect();
    Built {
        meshes,
        lights: c.lights.into_inner(),
        always: c.always.into_inner(),
        doors: c.doors.into_inner(),
    }
}

/// The buildings of a tile, except those which a station or a landmark
/// replaces.
fn shown<'a>(tile: &'a Tile, streets: &Streets) -> Vec<Cow<'a, Building>> {
    tile.buildings
        .iter()
        .filter(|b| {
            let ring = crate::kit::ring(&b.footprint.outer);
            !crate::stations::replaces(tile, streets, b)
                && !crate::props::grounds::stands_for(&ring)
                && !campus::absorbs(b)
                && !crate::landmarks::replaces(crate::kit::centroid(&ring).as_dvec2())
        })
        .flat_map(|b| {
            if let Some(known) = airport::corrected(b) {
                return known.into_iter().map(Cow::Owned).collect();
            }
            let known = crate::stations::above(b).map_or_else(|| fronts::corrected(b), |b| vec![b]);
            if !known.is_empty() {
                return known.into_iter().map(Cow::Owned).collect();
            }
            if crate::stations::open_roof(tile, b) {
                return vec![Cow::Owned(Building {
                    kind: BuildingKind::Shelter,
                    ..b.clone()
                })];
            }
            vec![Cow::Borrowed(b)]
        })
        .collect()
}

fn prepare<'a>(
    shown: &'a [Cow<'_, Building>],
    tile: &Tile,
    roads: &'a RoadGraph,
    surface: &TileSurface,
    streets: &Streets,
) -> Vec<Lot<'a>> {
    let names = |h: &Hit| {
        let name = roads.edges[h.edge.ix()].name?;
        Some(roads.names[name as usize].as_str())
    };
    lot::lots(
        shown.iter().map(Cow::as_ref),
        origin(tile),
        streets,
        &names,
        &|p| pavement(tile, surface, p),
    )
}

/// Elevation of the pavement at a world position.
fn pavement(tile: &Tile, surface: &TileSurface, p: Vec2) -> f32 {
    let z = terrain(tile, p);
    let hit = surface.at(p.as_dvec2(), z as f64, 2.0);
    // An opening in the street shows the floor of a hall.
    hit.map(|h| h.z as f32).filter(|h| z - h < 4.5).unwrap_or(z)
}

/// The streets through a building.
fn passage(c: &Ctx, l: &Lot) -> Option<Passage> {
    if l.src.min_height > 3.0 || crate::stations::raised(l.src) {
        return None;
    }
    let outline = vec![l.outer.clone()];
    match fronts::passage(l.src) {
        Some(room) => Passage::measured(c.streets, outline, c.origin, l.base, room),
        None => Passage::find(c.streets, outline, c.origin, l.base, &|_| None, l.height),
    }
}

/// Leads streets through the building which `b` holds since vertex `from`.
fn thread(c: &Ctx, b: &mut Builder, l: &Lot, p: &Passage, from: usize, d: Detail) {
    // Garages have a ceiling and lamps already.
    let lined = l.kind() != BuildingKind::Parking;
    if lined {
        p.line(b);
    }
    p.open(b, from);
    if lined && d == Detail::Near {
        let (count, power) = if p.hall { (80, 12_000.0) } else { (12, 800.0) };
        for at in p.lamps(b, c.palette).into_iter().take(count) {
            if d == c.finest {
                c.ceiling(at, power);
            }
        }
    }
}

/// Origin of a tile's meshes: the southwest corner, at the lowest ground.
pub(crate) fn origin(tile: &Tile) -> DVec3 {
    let low = tile.terrain.iter().copied().fold(f32::MAX, f32::min);
    tile.id.origin().extend(low.floor() as f64)
}

/// Levels that switch at the given distances from the mesh's edge.
pub(crate) fn place(meshes: Vec<rtd_render::MeshData>, at: &[f32], origin: DVec3) -> Placed {
    let bounds = meshes
        .iter()
        .fold(rtd_render::Bounds::EMPTY, |b, m| b.union(m.bounds()));
    let r = bounds.radius();
    // The renderer measures size as radius times 1/tan(fov/2) over distance;
    // distances count from the mesh's edge.
    let size = |d: f32| 1.92 * r / (d + r * 0.7);
    let limits = at.iter().map(|&d| size(d)).chain([0.0]);
    Placed {
        lods: meshes
            .into_iter()
            .zip(limits)
            .map(|(mesh, screen_size)| Lod { mesh, screen_size })
            .collect(),
        origin,
        cast_shadows: true,
    }
}

/// Bilinear terrain height.
pub fn terrain(tile: &Tile, p: Vec2) -> f32 {
    use rtd_core::world::TERRAIN_CELLS as N;
    let o = tile.id.origin().as_vec2();
    let q = (p - o) / (TILE_SIZE as f32 / N as f32);
    let q = q.clamp(Vec2::ZERO, Vec2::splat(N as f32 - 0.001));
    let (i, j) = (q.x as usize, q.y as usize);
    let (s, t) = (q.x.fract(), q.y.fract());
    let z = |i: usize, j: usize| tile.terrain[j * (N + 1) + i];
    let a = z(i, j) + (z(i + 1, j) - z(i, j)) * s;
    let b = z(i, j + 1) + (z(i + 1, j + 1) - z(i, j + 1)) * s;
    a + (b - a) * t
}

fn draw(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    if fronts::draw(c, b, l, d) || airport::draw(c, b, l, d) || campus::draw(c, b, l, d) {
        return;
    }
    if l.src.min_height > 0.5 {
        if skyway::arch(c, b, l, d) {
            return;
        }
        return part(c, b, l, d);
    }
    // Foundation, where the ground falls away.
    let raised = crate::stations::raised(l.src);
    for w in l.walls.iter().filter(|w| w.low < -0.05 && !raised) {
        let s = Surface::ConcreteWall;
        b.rect(s, &w.f, 0.0, w.len, w.low - 0.3, 0.0, 0.0);
    }
    match style(l) {
        Style::Shop => commercial::small_shop(c, b, l, d),
        Style::Strip => industrial::strip_mall(c, b, l, d),
        Style::Store => industrial::big_box(c, b, l, d),
        Style::Other(style) => style(c, b, l, d),
    }
    pole::draw(c, b, l, d);
}

/// How to draw a building.
enum Style {
    Shop,
    Strip,
    Store,
    Other(fn(&Ctx, &mut Builder, &Lot, Detail)),
}

fn style(l: &Lot) -> Style {
    use BuildingKind::*;
    let core = matches!(
        l.district,
        District::Downtown | District::UnionStation | District::LoDo
    );
    let h = l.height;
    let mut rng = l.rng(7);
    match l.kind() {
        House if l.on_street("Colfax") && l.on_main_street() && h < 6.8 && l.area > 90.0 => {
            Style::Shop
        }
        House => Style::Other(homes::house),
        Garage => Style::Other(homes::garage),
        Shelter => Style::Other(commercial::canopy),
        Tank => Style::Other(tank),
        Parking => Style::Other(commercial::parking),
        Church => Style::Other(industrial::church),
        School if l.district == District::Campus => Style::Other(commercial::sandstone),
        _ if l.district == District::Campus && l.area > 250.0 => {
            Style::Other(commercial::sandstone)
        }
        _ if h > 32.0 => Style::Other(commercial::tower),
        _ if l.district == District::LoDo && rng.chance(0.85) => {
            Style::Other(commercial::old_brick)
        }
        School => Style::Other(commercial::school),
        Civic
            if l.area < 70.0
                && h < 6.0
                && l.src.name.is_none()
                && l.walls.iter().all(|w| w.party < 2.0) =>
        {
            Style::Other(homes::service)
        }
        Civic | Station => Style::Other(commercial::civic),
        Hospital => Style::Other(commercial::suburban_office),
        Hotel if h < 10.5 && l.on_street("Colfax") => Style::Other(industrial::motel),
        Hotel => Style::Other(commercial::tower),
        // Surveys tag many shops for the offices or the homes upstairs.
        Apartments | Office
            if l.on_main_street()
                && l.area < 1500.0
                && (h < 6.8 || h < 11.0 && rng.chance(0.5)) =>
        {
            if h > 6.8 {
                Style::Other(commercial::old_brick)
            } else {
                Style::Shop
            }
        }
        Apartments => match l.district {
            _ if h > 22.0 => Style::Other(commercial::tower),
            District::CapitolHill | District::Prewar => match rng.below(10) {
                0..=5 => Style::Other(commercial::old_apartments),
                6 | 7 => Style::Other(commercial::slab_apartments),
                _ => Style::Other(commercial::five_over_one),
            },
            District::Midcentury if h < 13.0 && rng.chance(0.6) => {
                Style::Other(commercial::slab_apartments)
            }
            _ if h < 7.5 => Style::Other(commercial::slab_apartments),
            _ => Style::Other(commercial::five_over_one),
        },
        // Mappers tag, e.g., Boulder's post office as a warehouse.
        Industrial if core || l.district == District::BoulderCore => {
            Style::Other(commercial::old_brick)
        }
        Industrial => Style::Other(industrial::warehouse),
        Retail | Office | Other => {
            if l.district == District::RiNo && l.area > 500.0 {
                return if rng.chance(0.5) && h < 12.0 {
                    Style::Other(industrial::warehouse)
                } else {
                    Style::Other(commercial::old_brick)
                };
            }
            if l.kind() == Office && (core || h > 13.0) {
                return if h < 22.0 && rng.chance(0.45) {
                    Style::Other(commercial::old_brick)
                } else if core {
                    Style::Other(commercial::tower)
                } else {
                    Style::Other(commercial::suburban_office)
                };
            }
            if l.area > 2600.0 && h < 14.0 {
                return Style::Store;
            }
            let old = !matches!(l.district, District::Suburb | District::Midcentury);
            if old && h > 6.8 {
                Style::Other(commercial::old_brick)
            } else if old && l.area < 700.0 {
                Style::Shop
            } else if l.kind() == Office {
                Style::Other(commercial::suburban_office)
            } else if l.front().len > 16.0 && l.area > 300.0 {
                Style::Strip
            } else {
                Style::Shop
            }
        }
    }
}

/// Water and fuel tanks: painted steel under a shallow lid.
fn tank(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let paint = rng.pick(&[
        [226, 224, 214, 255],
        [206, 196, 172, 255],
        [168, 178, 164, 255],
    ]);
    let s = crate::kit::Skin::new(c.palette.matte, paint);
    let top = l.base + l.height;
    b.band(s, &l.outer, l.base - 0.3, top);
    b.floor(s.shaded(0.94), &l.poly, top, true);
    if d == Detail::Near {
        // Rail around the lid.
        let rail = crate::kit::inset(&l.outer, 0.15);
        b.band(s.shaded(0.8), &rail, top + 0.95, top + 1.05);
    }
}

/// Building parts that start above the ground: crowns, bridges, and
/// overhangs.
fn part(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let color = l
        .src
        .color
        .map_or([190, 192, 190, 255], |c| [c[0], c[1], c[2], 255]);
    let s = crate::kit::Skin::new(c.palette.paint, color);
    let (z0, z1) = (l.base + l.src.min_height, l.base + l.height);
    let story = (2.0..=6.0).contains(&(z1 - z0)) && l.src.min_height < 8.0 && l.area > 60.0;
    if story && d != Detail::Far {
        return raised_story(c, b, l, d);
    }
    if z1 - z0 > 6.0 {
        let cur = crate::facades::Curtain {
            glass: crate::palette::Glass::Office,
            spandrel: s,
            metal: color,
            bay: 1.6,
            story: 3.7,
            band: 1.0,
            fin: 0.08,
            fin_width: 0.06,
        };
        for w in &l.walls {
            let v = [l.src.min_height, l.height];
            crate::facades::curtain(b, c.palette, &w.f, [0.0, w.len], v, &cur, d);
        }
    } else {
        for w in &l.walls {
            b.rect(s, &w.f, 0.0, w.len, l.src.min_height, l.height, 0.0);
        }
    }
    b.floor(s, &l.poly, z1, true);
    b.floor(s.shaded(0.7), &l.poly, z0, false);
}

/// The story over the walk at 101 West Colfax Avenue.
const TERRACE: Vec2 = Vec2::new(1025.0, -1356.0);

/// A story over a walk, a street, or an entrance.
fn raised_story(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let color = l
        .src
        .color
        .map_or(rgb(0xe4e0d6), |[r, g, b]| [r, g, b, 255]);
    let stone = Skin::new(Surface::ConcretePanel.into(), color);
    let panels = Cladding {
        joints: Joints::Precast,
        ..Cladding::default()
    };
    let low = l.src.min_height;
    for w in &l.walls {
        let skin = stone.clad(panels, 0.0);
        b.rect(skin, &w.f, 0.0, w.len, low, l.height, 0.0);
        for v in [low, l.height - 0.25] {
            b.bar(stone, &w.f, 0.0, w.len, v, v + 0.25, 0.0, 0.06, skip::BACK);
        }
    }
    let under = l.base + low;
    let soffit = Skin::new(c.palette.soffit, rgb(0xe9e8e2));
    b.floor(soffit, &l.poly, under, false);

    let world = c.origin.truncate().as_vec2();
    if !contains(&l.outer, TERRACE - world) {
        b.floor(stone, &l.poly, l.base + l.height, true);
        return;
    }
    commercial::roof(c, b, l, [stone, stone], None, 1.0, true, d);
    let below: Vec<Vec<Vec2>> = c
        .tile
        .buildings
        .iter()
        .filter(|o| o.min_height < 1.0)
        .map(|o| ring(&o.footprint.outer))
        .collect();
    let open = |p: Vec2| contains(&l.outer, p) && !below.iter().any(|r| contains(r, p + world));
    for w in l.walls.iter().filter(|w| w.party < 2.0 && w.len > 4.0) {
        let n = (w.len / 6.0).ceil() as u32;
        for k in 0..n {
            let u = w.len * (k as f32 + 0.5) / n as f32;
            let at = w.f.at(u, 0.0, -0.9).truncate();
            if !open(at) || c.streets.clearance(at + world) < 1.0 {
                continue;
            }
            let foot = (c.ground)(at + world) - c.origin.z as f32;
            b.tube(
                stone,
                at.extend(foot),
                at.extend(under),
                0.28,
                0.28,
                12,
                false,
            );
        }
    }

    // Lamps in the ceiling; every other one lights the walk.
    const APART: f32 = 3.6;
    let (middle, axis, half) = bounding_box(&l.outer);
    let [nx, ny] = [half.x, half.y].map(|h| (h / APART) as i32);
    let mut lit = 0;
    for (i, j) in (-nx..=nx).flat_map(|i| (-ny..=ny).map(move |j| (i, j))) {
        let at = middle + (axis * i as f32 + axis.perp() * j as f32) * APART;
        if !open(at) {
            continue;
        }
        if d == Detail::Near {
            let f = Frame {
                o: at.extend(under - 0.01),
                r: axis.extend(0.0),
                up: -axis.perp().extend(0.0),
                n: -Vec3::Z,
            };
            let lamp = c.palette.lamp(Lamp::Ceiling);
            b.rect(lamp, &f, -0.12, 0.12, -0.12, 0.12, 0.0);
        }
        if d == c.finest && (i + j) % 2 == 0 && lit < 8 {
            c.spot(
                at.extend(under - 0.1),
                -Vec3::Z,
                [1.0, 0.9, 0.76],
                160.0,
                9.0,
            );
            lit += 1;
        }
    }
}
