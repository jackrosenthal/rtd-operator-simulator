//! The University of Colorado Boulder: sandstone laid in thin courses, trim of
//! limestone, and red tile roofs with the shapes which lidar measured.

use std::sync::LazyLock;

use glam::{Vec2, Vec3};
use rtd_core::world::Building;
use rtd_render::Surface;
use serde::Deserialize;

use super::Ctx;
use super::lot::Lot;
use crate::facades::{self, Detail, Fill, Opening, Window};
use crate::kit::{Builder, Color, Frame, Rng, Skin, polygon, rgb, ring, skip};
use crate::landmarks::clip;
use crate::palette::Glass;
use crate::roofs::{self, FASCIA, Flat, Rect, Sides};

/// Pale trim around windows and doors, over plaster.
const LIMESTONE: Color = rgb(0xf7ecd6);
const TIMBER: Color = rgb(0x5a4636);
const EAVE: f32 = 0.55;
const RAKE: f32 = 0.2;
const PARAPET: f32 = 0.6;
/// Reach in meters, from a street, of detail that only a close look shows.
const SEEN: f32 = 90.0;

static KNOWN: LazyLock<Vec<Known>> = LazyLock::new(|| {
    let file: File =
        rtd_core::assets::load("campus/buildings.toml").expect("bundled campus parses");
    let mut all = file.building;
    all.iter_mut().for_each(Known::prepare);
    let parts: Vec<Part> = all.iter().flat_map(|k| k.parts.clone()).collect();
    for p in all.iter_mut().flat_map(|k| &mut k.parts) {
        let size = |p: &Part| p.rect.half.length() + 2.0;
        let near: Vec<&Part> = parts
            .iter()
            .filter(|o| o.rect.center.distance(p.rect.center) < size(o) + size(p))
            .collect();
        p.join(&near);
    }
    all
});

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    building: Vec<Known>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
enum Style {
    /// Charles Klauder's campus of 1917 on, and what follows that.
    #[default]
    Klauder,
    /// Panels of sandstone in a frame of limestone.
    Framed,
    /// Concrete cast between boards, over a foot of sandstone.
    Concrete,
    /// Red brick from before 1917.
    Brick,
    Tan,
    /// Sandstone with wide glass.
    Modern,
    /// Service buildings with few windows.
    Plain,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Known {
    #[serde(default)]
    #[allow(dead_code)]
    name: String,
    /// Middle of the largest footprint on the map, in meters east and north of
    /// Union Station.
    at: [f32; 2],
    /// Elevation of the ground floor.
    base: f32,
    /// Degrees counterclockwise.
    turn: f32,
    #[serde(default)]
    style: Style,
    /// Gray shingles in place of red tiles.
    #[serde(default)]
    shingle: bool,
    /// Meters from floor to floor, and from window to window.
    story: Option<f32>,
    bay: Option<f32>,
    /// West, east, south, and north edges along the turned axes from the
    /// middle, eave height, pitch, sloping sides (1 west, 2 east, 4 south,
    /// 8 north), run of the slope or 0 for the whole roof, and height of the
    /// middle.
    roofs: Vec<[f32; 9]>,
    /// Main doors, in meters east and north of Union Station.
    #[serde(default)]
    doors: Vec<[f32; 2]>,
    /// Chimneys: east, north, width, depth, and height above the ground floor.
    #[serde(default)]
    chimneys: Vec<[f32; 5]>,
    #[serde(default)]
    rows: Vec<Row>,
    #[serde(default)]
    tops: Vec<Top>,
    #[serde(skip)]
    parts: Vec<Part>,
}

/// Openings which replace the even windows on a stretch of wall, or a blank
/// stretch without any.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    /// Middle of the stretch, in meters east and north of Union Station.
    at: [f32; 2],
    /// The whole wall when absent.
    wide: Option<f32>,
    /// Foot and top above the ground floor.
    v: [f32; 2],
    #[serde(default)]
    n: u32,
    /// Width of an opening.
    #[serde(default)]
    w: f32,
    /// Height of the arch.
    #[serde(default)]
    rise: f32,
    #[serde(default = "shallow")]
    recess: f32,
    #[serde(default = "sash")]
    lights: [u8; 2],
    /// Whether people walk through, so that no glass fills the openings.
    #[serde(default)]
    open: bool,
    /// Whether posts of limestone stand between the openings.
    #[serde(default)]
    posts: bool,
}

fn shallow() -> f32 {
    0.24
}

fn sash() -> [u8; 2] {
    [2, 4]
}

/// What stands on a tower.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Top {
    kind: Crown,
    at: [f32; 2],
    /// Foot above the ground floor.
    z: f32,
    /// Half the width, and height.
    size: [f32; 2],
}

#[derive(Clone, Copy, Debug, Deserialize)]
enum Crown {
    /// Round slab of concrete.
    Disc,
    /// Tapered glass box.
    Lantern,
    Dome,
    Mast,
}

impl Known {
    fn prepare(&mut self) {
        let axis = Vec2::from_angle(self.turn.to_radians());
        let at = Vec2::from(self.at);
        self.parts = self
            .roofs
            .iter()
            .map(|&[x0, x1, y0, y1, eave, pitch, sides, run, middle]| {
                let mid = Vec2::new(x0 + x1, y0 + y1) / 2.0;
                Part {
                    rect: Rect {
                        center: at + axis * mid.x + axis.perp() * mid.y,
                        axis,
                        half: Vec2::new(x1 - x0, y1 - y0) / 2.0,
                    },
                    foot: self.base,
                    eave: self.base + eave,
                    pitch,
                    sides: sides as u8,
                    run: if run > 0.0 { run } else { f32::MAX },
                    middle: self.base + middle,
                    reach: [0.0; 4],
                    runs: Default::default(),
                }
            })
            .collect();
    }
}

/// One roof over a rectangle.  Sides count from the west, east, and south to
/// the north, before turning.
#[derive(Clone, Debug)]
struct Part {
    rect: Rect,
    foot: f32,
    eave: f32,
    pitch: f32,
    sides: u8,
    run: f32,
    middle: f32,
    /// How far the roof reaches past each side, below the next roof.
    reach: [f32; 4],
    runs: [Vec<Run>; 4],
}

/// Stretch of a side, in meters from the left end, and the elevation of the
/// roof which touches the wall there.
#[derive(Clone, Debug)]
struct Run {
    u: [f32; 2],
    roof: Option<f32>,
}

impl Part {
    fn slopes(&self, k: usize) -> bool {
        self.sides >> k & 1 == 1
    }

    fn sloped(&self) -> impl Iterator<Item = usize> + Clone {
        let sides = self.sides;
        (0..4).filter(move |k| sides >> k & 1 == 1)
    }

    /// Meters inward from side `k`, at a point along the axes.
    fn inward(&self, k: usize, q: Vec2) -> f32 {
        let h = self.rect.half;
        [q.x + h.x, h.x - q.x, q.y + h.y, h.y - q.y][k]
    }

    fn local(&self, p: Vec2) -> Vec2 {
        let d = p - self.rect.center;
        Vec2::new(d.dot(self.rect.axis), d.dot(self.rect.axis.perp()))
    }

    /// Elevation of the roof at a point along the axes.
    fn height(&self, q: Vec2) -> f32 {
        let Some(d) = self.sloped().map(|k| self.inward(k, q)).reduce(f32::min) else {
            return self.eave;
        };
        if d > self.run {
            self.middle
        } else {
            self.eave + self.pitch * d
        }
    }

    /// Elevation of the roof over a world position.
    fn over(&self, p: Vec2) -> Option<f32> {
        let q = self.local(p);
        let inside = (0..4).all(|k| self.inward(k, q) > -0.05);
        inside.then(|| self.height(q))
    }

    /// Ends of a side, from left to right as seen from outside.
    fn side(&self, k: usize) -> [Vec2; 2] {
        let h = self.rect.half;
        match k {
            0 => [Vec2::new(-h.x, h.y), Vec2::new(-h.x, -h.y)],
            1 => [Vec2::new(h.x, -h.y), Vec2::new(h.x, h.y)],
            2 => [Vec2::new(-h.x, -h.y), Vec2::new(h.x, -h.y)],
            _ => [Vec2::new(h.x, h.y), Vec2::new(-h.x, h.y)],
        }
    }

    fn world(&self, q: Vec2) -> Vec2 {
        self.rect.at(q.x, q.y)
    }

    /// Finds the roofs which touch the sides, and leads the ridge into the slope
    /// of the next one.
    fn join(&mut self, near: &[&Part]) {
        for k in 0..4 {
            self.runs[k] = self.runs(k, near);
            if self.slopes(k) {
                continue;
            }
            let [a, z] = self.side(k);
            let out = -(z - a).perp().normalize();
            let mid = (a + z) / 2.0;
            let ridge = self.height(mid - out * 0.1);
            let beside = self.world(mid + out * 0.4);
            let next = near
                .iter()
                .find(|p| p.sides != 0 && p.over(beside).is_some_and(|h| h < ridge));
            if let Some(n) = next {
                let deep = (ridge - n.eave) / n.pitch.max(0.1);
                self.reach[k] = deep.clamp(0.0, n.rect.half.min_element());
            }
        }
    }

    fn runs(&self, k: usize, near: &[&Part]) -> Vec<Run> {
        let [a, z] = self.side(k);
        let len = a.distance(z);
        let along = (z - a) / len;
        let steps = (len / 0.5).ceil().max(1.0) as usize;
        let step = len / steps as f32;
        let mut runs: Vec<Run> = Vec::new();
        for i in 0..steps {
            let q = a + along * (i as f32 + 0.5) * step - along.perp() * 0.5;
            let at = self.world(q);
            let roof = near.iter().filter_map(|p| p.over(at)).reduce(f32::max);
            let end = (i + 1) as f32 * step;
            if let Some(last) = runs.last_mut() {
                let same = match (last.roof, roof) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a - b).abs() < 0.8,
                    _ => false,
                };
                if same {
                    last.u[1] = end;
                    last.roof = last.roof.zip(roof).map(|(a, b)| a.min(b));
                    continue;
                }
            }
            runs.push(Run {
                u: [end - step, end],
                roof,
            });
        }
        runs
    }
}

/// The middle of a known footprint may lie this far from the packed one.
const NEAR: f32 = 1.0;

fn middle(b: &Building) -> Vec2 {
    crate::kit::centroid(&ring(&b.footprint.outer))
}

fn find(b: &Building) -> Option<&'static Known> {
    let c = middle(b);
    KNOWN.iter().find(|k| c.distance(Vec2::from(k.at)) < NEAR)
}

/// Whether a known building takes the place of one which the map draws in
/// pieces.
pub fn absorbs(b: &Building) -> bool {
    let c = middle(b);
    let near = |k: &&Known| c.distance(Vec2::from(k.at)) < 200.0;
    KNOWN
        .iter()
        .filter(near)
        .any(|k| k.parts.iter().any(|p| p.over(c).is_some()))
        && find(b).is_none()
}

/// Draws a measured building of the campus; false for others.
pub fn draw(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) -> bool {
    let Some(known) = find(l.src) else {
        return false;
    };
    let origin = c.origin;
    let shift = origin.truncate().as_vec2();
    let skins = Skins::new(c, known);
    for (i, world) in known.parts.iter().enumerate() {
        let mut part = world.clone();
        part.rect.center -= shift;
        for z in [&mut part.foot, &mut part.eave, &mut part.middle] {
            *z -= origin.z as f32;
        }
        let mut rng = l.rng(40 + i as u64);
        cover(c, b, l, &part, &skins, &mut rng, d);
        for k in 0..4 {
            walls(c, b, known, world, &part, k, &skins, d);
        }
    }
    for &[x, y, wide, deep, high] in &known.chimneys {
        let at = Vec2::new(x, y) - shift;
        let axis = Vec2::from_angle(known.turn.to_radians());
        let foot = known.base - origin.z as f32;
        chimney(c, b, at, axis, [wide, deep], [foot, foot + high], &skins, d);
    }
    for t in &known.tops {
        let at = (Vec2::from(t.at) - shift).extend(known.base + t.z - origin.z as f32);
        crown(c, b, t, at, known.turn.to_radians(), &skins, d);
    }
    true
}

struct Skins {
    wall: Skin,
    trim: Skin,
    tile: Skin,
    timber: Skin,
    frame: Color,
}

impl Skins {
    fn new(c: &Ctx, k: &Known) -> Self {
        let p = c.palette;
        let mut rng = Rng::at(k.at[0], k.at[1]);
        let wall = match k.style {
            Style::Brick => Skin::new(Surface::BrickRed.into(), rgb(0xf2dcd2)),
            Style::Tan => Skin::new(Surface::BrickTan.into(), rgb(0xffeedd)),
            Style::Concrete => Skin::new(Surface::ConcreteWall.into(), rgb(0xe8d8c8)),
            _ => Skin::new(p.sandstone, crate::kit::WHITE).shaded(rng.range(0.93, 1.0)),
        };
        Self {
            wall,
            trim: Skin::new(Surface::Plaster.into(), LIMESTONE),
            tile: if k.shingle {
                Skin::new(p.shingle, rgb(0x7f858c))
            } else {
                Skin::from(p.tile).shaded(rng.range(0.88, 1.0))
            },
            timber: Skin::new(p.paint, TIMBER),
            frame: rgb(0x3d342c),
        }
    }
}

/// Draws the roof of a part in tile space.
fn cover(c: &Ctx, b: &mut Builder, l: &Lot, p: &Part, s: &Skins, rng: &mut Rng, d: Detail) {
    let deck = l.roofed(c.palette.membrane, Skin::from(Surface::RoofGravel));
    let flat = |b: &mut Builder, ring: &[Vec2], z: f32, rise: f32, rng: &mut Rng| {
        let f = Flat {
            deck,
            parapet: s.wall.shaded(0.9),
            cap: s.trim,
            rise,
            width: 0.35,
            lip: 0.06,
        };
        roofs::flat(b, &polygon(ring), z + rise, &f, d);
        if crate::kit::area(ring) > 150.0 {
            roofs::equipment(b, c.palette, ring, z, rng, d);
        }
    };
    if p.sides == 0 {
        flat(b, &p.rect.corners(), p.eave, PARAPET, rng);
        return;
    }
    let h = p.rect.half;
    let past = |k: usize| {
        if p.slopes(k) {
            EAVE
        } else if p.reach[k] > 0.0 {
            p.reach[k]
        } else {
            RAKE
        }
    };
    let (lo, hi) = (
        Vec2::new(-h.x - past(0), -h.y - past(2)),
        Vec2::new(h.x + past(1), h.y + past(3)),
    );
    let whole = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
    // Half planes as `n . q + c >= 0`, where side `k` lies `inward` meters off.
    let inward = |k: usize| {
        let n = [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y][k];
        (n, p.inward(k, Vec2::ZERO))
    };
    for k in p.sloped() {
        let (n, at) = inward(k);
        let mut piece = whole.to_vec();
        for (m, off) in p.sloped().filter(|&j| j != k).map(inward) {
            piece = clip(&piece, m - n, off - at);
        }
        if p.run < f32::MAX {
            piece = clip(&piece, -n, p.run - at);
        }
        if piece.len() < 3 {
            continue;
        }
        slope(b, p, k, &piece, s, d);
    }
    if p.run == f32::MAX {
        return;
    }
    let mut middle = p.rect.corners().map(|q| p.local(q)).to_vec();
    for (n, at) in p.sloped().map(inward) {
        middle = clip(&middle, n, at - p.run);
    }
    if middle.len() < 3 {
        return;
    }
    let ring: Vec<Vec2> = middle.iter().map(|&q| p.world(q)).collect();
    let top = p.eave + p.pitch * p.run;
    if p.middle > top + 0.4 {
        let z = [top - 0.4, p.middle];
        b.band(
            Skin::new(Surface::Stucco.into(), rgb(0xe6d6c4)),
            &ring,
            z[0],
            z[1],
        );
        b.floor(deck, &polygon(&ring), p.middle, true);
    } else {
        let low = p.middle.min(top - 0.1);
        flat(b, &ring, low, top - low, rng);
    }
}

/// One slope of tiles over a polygon along the axes of the part.
fn slope(b: &mut Builder, p: &Part, k: usize, piece: &[Vec2], s: &Skins, d: Detail) {
    let [a, z] = p.side(k);
    let along = (z - a).normalize();
    let axis = |q: Vec2| p.rect.axis * q.x + p.rect.axis.perp() * q.y;
    let out = axis(-along.perp());
    let n = (out * p.pitch).extend(1.0).normalize();
    let t = axis(along).extend(0.0).extend(1.0);
    let long = (1.0 + p.pitch * p.pitch).sqrt();
    let at = |q: Vec2| {
        let z = p.eave + p.pitch * p.inward(k, q);
        p.world(q).extend(z)
    };
    let first: Vec<u32> = piece
        .iter()
        .map(|&q| {
            let uv = Vec2::new(q.dot(along), p.inward(k, q) * long);
            b.vertex(at(q), n, t, uv, s.tile.color)
        })
        .collect();
    for i in 1..first.len() - 1 {
        b.indices(s.tile.mat, &[first[0], first[i], first[i + 1]]);
    }
    if d != Detail::Near {
        return;
    }
    for i in 0..piece.len() {
        let (q, r) = (piece[i], piece[(i + 1) % piece.len()]);
        if q.distance(r) < 0.3 {
            continue;
        }
        let on = |f: &dyn Fn(Vec2) -> f32| f(q).abs() < 0.02 && f(r).abs() < 0.02;
        let (u, v) = (at(q), at(r));
        if on(&|x| p.inward(k, x) + EAVE) {
            let f = Frame::wall(u, v);
            b.rect(s.timber, &f, 0.0, u.distance(v), -FASCIA, 0.0, 0.0);
            let deep = out.extend(0.0) * (EAVE + 0.1);
            let low = Vec3::Z * FASCIA;
            b.shaded(130, |b| {
                b.quad(s.timber, [u - low - deep, v - low - deep, v - low, u - low]);
            });
        } else if p
            .sloped()
            .any(|j| j > k && on(&|x| p.inward(j, x) - p.inward(k, x)))
        {
            b.tube(s.tile.shaded(0.95), u, v, 0.13, 0.13, 6, false);
        } else if (0..4).any(|j| !p.slopes(j) && on(&|x| p.inward(j, x) + RAKE)) {
            // The rake: a board which faces out of the gable.
            let low = Vec3::Z * FASCIA;
            b.quad(s.timber, [u - low, v - low, v, u]);
        }
    }
}

/// Walls along one side of a part.  `world` finds the neighbors, and `p` lies
/// in tile space.
#[allow(clippy::too_many_arguments)]
fn walls(
    c: &Ctx,
    b: &mut Builder,
    known: &Known,
    world: &Part,
    p: &Part,
    k: usize,
    s: &Skins,
    d: Detail,
) {
    let [a, z] = p.side(k);
    let len = a.distance(z);
    let along = (z - a) / len;
    let out = -along.perp();
    let shift = c.origin.truncate().as_vec2();
    let lift = c.origin.z as f32;
    let f = Frame::wall(p.world(a).extend(p.foot), p.world(z).extend(p.foot));
    let mid = world.world((a + z) / 2.0);
    let street = c.streets.front(mid, SEEN);
    let seen = street.is_some_and(|h| (h.point - mid).dot(f.n.truncate()) > 0.0);
    let d = if d == Detail::Near && !seen {
        Detail::Middle
    } else {
        d
    };
    let rise = if p.sides == 0 { PARAPET } else { 0.0 };
    let height = |u: f32| p.height(a + along * u - out * 0.01) - p.foot;
    // Sheds stand taller on the side which does not slope.
    let eave = height(0.02).min(height(len - 0.02)) + rise;
    for run in &world.runs[k] {
        let u = run.u;
        let Some(roof) = run.roof else {
            let ground = |u: f32| {
                let at = f.at(u, 0.0, 0.3).truncate() + shift;
                (c.ground)(at) - lift - p.foot
            };
            let ends = [u[0], (u[0] + u[1]) / 2.0, u[1]].map(ground);
            let deep = ends.into_iter().fold(f32::MAX, f32::min) - 0.4;
            facade(c, b, known, &f, u, [deep, eave], ends, s, d);
            continue;
        };
        let low = roof - known.base;
        if low < eave - 0.15 {
            facade(c, b, known, &f, u, [low - 0.4, eave], [low; 3], s, d);
        }
    }
    if p.slopes(k) || p.sides == 0 {
        return;
    }
    // The gable.
    let mut cuts = vec![0.0, len / 2.0, len];
    if p.run < len / 2.0 {
        cuts.extend([p.run, p.run + 0.01, len - p.run - 0.01, len - p.run]);
    }
    cuts.sort_by(f32::total_cmp);
    for w in cuts.windows(2) {
        let (g, h) = (height(w[0] + 1e-3), height(w[1] - 1e-3));
        if g.max(h) > eave + 0.02 {
            let uv = [
                Vec2::new(w[0], eave),
                Vec2::new(w[1], eave),
                Vec2::new(w[1], h),
                Vec2::new(w[0], g),
            ];
            b.quad_uv(s.wall, uv.map(|q| f.at(q.x, q.y, 0.0)), uv);
        }
    }
}

/// Rhythm of the windows.
struct Rhythm {
    bay: f32,
    story: f32,
    /// Width, height, and height above the floor of a window.
    size: [f32; 3],
    lights: [u8; 2],
}

fn rhythm(k: &Known) -> Rhythm {
    let mut rng = Rng::at(k.at[0], k.at[1]);
    let (bay, story, size, lights) = match k.style {
        Style::Klauder => {
            let wide = rng.pick(&[1.25, 1.5, 1.9]);
            let across = if wide > 1.6 { 3 } else { 2 };
            (wide + 2.0, 3.9, [wide, 2.05, 0.85], [across, 4])
        }
        Style::Framed => (3.2, 3.8, [1.15, 2.3, 0.75], [1, 2]),
        Style::Concrete => (3.6, 3.9, [2.6, 1.7, 1.0], [3, 1]),
        Style::Brick | Style::Tan => (3.3, 4.1, [1.2, 2.4, 0.8], [2, 2]),
        Style::Modern => (4.0, 4.2, [2.4, 2.5, 0.7], [2, 2]),
        Style::Plain => (7.0, 4.2, [1.4, 1.3, 1.6], [2, 2]),
    };
    Rhythm {
        bay: k.bay.unwrap_or(bay),
        story: k.story.unwrap_or(story),
        size,
        lights,
    }
}

/// Wall `u` from `low` to `top` above the ground floor, over `ground` at the
/// ends and in the middle.
#[allow(clippy::too_many_arguments)]
fn facade(
    c: &Ctx,
    b: &mut Builder,
    known: &Known,
    f: &Frame,
    [u0, u1]: [f32; 2],
    [low, top]: [f32; 2],
    ground: [f32; 3],
    s: &Skins,
    d: Detail,
) {
    let r = rhythm(known);
    let wide = u1 - u0;
    let foot = |u: f32| {
        let t = ((u - u0) / wide * 2.0).clamp(0.0, 2.0);
        if t < 1.0 {
            ground[0] + (ground[1] - ground[0]) * t
        } else {
            ground[1] + (ground[2] - ground[1]) * (t - 1.0)
        }
    };
    let shift = c.origin.truncate().as_vec2();
    let door = known.doors.iter().find_map(|&at| {
        let at = Vec2::from(at) - shift - f.o.truncate();
        let (u, out) = (at.dot(f.r.truncate()), at.dot(f.n.truncate()));
        (out.abs() < 2.5 && u > u0 + 1.9 && u < u1 - 1.9 && ground[1] < 3.0).then_some(u)
    });
    let rows: Vec<(&Row, [f32; 2])> = known
        .rows
        .iter()
        .filter_map(|r| {
            let at = Vec2::from(r.at) - shift - f.o.truncate();
            let (u, out) = (at.dot(f.r.truncate()), at.dot(f.n.truncate()));
            let half = r.wide.map_or(f32::MAX, |w| w / 2.0);
            let hit = out.abs() < 2.5 && u > u0 && u < u1;
            hit.then(|| (r, [(u - half).max(u0), (u + half).min(u1)]))
        })
        .collect();
    let taken = |u: [f32; 2], v: [f32; 2]| {
        rows.iter()
            .any(|(r, s)| u[1] > s[0] && u[0] < s[1] && v[1] > r.v[0] - 0.3 && v[0] < r.v[1] + 0.5)
    };
    // Concrete ends of the Engineering Center have no windows.
    let blank = known.style == Style::Concrete && wide < 14.0;
    let count = if blank {
        0
    } else {
        ((wide - 0.9) / r.bay).round().max(0.0) as i32
    };
    let bay = (wide - 0.9) / count.max(1) as f32;
    let floors = ((top - low) / r.story).ceil() as i32 + 1;
    let first = (low / r.story).floor() as i32;
    let mut openings = Vec::new();
    let mut window = Window::new(Glass::Office, s.frame, r.lights[0], r.lights[1]);
    window.recess = 0.24;
    if d != Detail::Near {
        window = window.trimmed(s.trim);
    }
    for floor in first..first + floors {
        for i in 0..count {
            let u = u0 + 0.45 + (i as f32 + 0.5) * bay;
            let v = floor as f32 * r.story + r.size[2];
            let room = top - 0.35 - v;
            let high = r.size[1].min(room).min(r.story - r.size[2] - 0.45);
            let half = r.size[0] / 2.0;
            let blocked = door.is_some_and(|at| (at - u).abs() < 2.8 && v < foot(at) + 5.0)
                || taken([u - half, u + half], [v, v + high]);
            if high < 0.9 || v < foot(u) + 0.35 || bay < r.size[0] + 0.5 || blocked {
                continue;
            }
            openings.push(Opening::new(u, r.size[0], v, high, Fill::Window(window)));
        }
    }
    let even = openings.len();
    for (r, [a, z]) in &rows {
        let step = (z - a) / r.n.max(1) as f32;
        let mut window = Window::new(Glass::Office, s.frame, r.lights[0], r.lights[1]);
        window.recess = r.recess;
        let fill = if r.open {
            Fill::Void
        } else {
            Fill::Window(window)
        };
        openings.extend((0..r.n).map(|i| {
            let u = a + (i as f32 + 0.5) * step;
            Opening::new(u, r.w, r.v[0], r.v[1] - r.v[0], fill)
        }));
    }
    facades::punched(b, c.palette, f, s.wall, [u0, u1, low, top], &openings, d);
    if d != Detail::Far {
        for (r, span) in &rows {
            dress(b, f, r, *span, s, d);
        }
    }
    if let Some(u) = door {
        portal(c, b, f, u, foot(u), s, d);
    }
    if d == Detail::Far {
        return;
    }
    if known.style == Style::Framed {
        for i in 0..=count {
            let u = u0 + 0.45 + i as f32 * bay;
            let cuts = rows
                .iter()
                .filter(|(_, [a, z])| u > a - 0.3 && u < z + 0.3)
                .map(|(r, _)| r.v);
            for [v, w] in rest([low, top], cuts) {
                b.bar(s.trim, f, u - 0.28, u + 0.28, v, w, 0.0, 0.14, skip::BACK);
            }
        }
        for floor in first..first + floors {
            let v = floor as f32 * r.story;
            if v > low && v + 0.5 < top {
                let cuts = rows
                    .iter()
                    .filter(|(r, _)| v + 0.4 > r.v[0] && v - 0.1 < r.v[1])
                    .map(|(_, span)| *span);
                for [u, w] in rest([u0, u1], cuts) {
                    b.bar(s.trim, f, u, w, v - 0.1, v + 0.4, 0.0, 0.1, skip::BACK);
                }
            }
        }
    }
    if d != Detail::Near {
        return;
    }
    for o in &openings[..even] {
        surround(b, f, o, s.trim);
    }
    if known.style == Style::Klauder && wide > 6.0 && top > r.story * 2.0 {
        let v = r.story;
        if low < v - 1.0 {
            b.bar(s.trim, f, u0, u1, v - 0.02, v + 0.2, 0.0, 0.05, skip::BACK);
        }
    }
}

/// What remains of a stretch without the cuts.
fn rest(whole: [f32; 2], cuts: impl Iterator<Item = [f32; 2]>) -> Vec<[f32; 2]> {
    let mut left = vec![whole];
    for [a, z] in cuts {
        left = left
            .into_iter()
            .flat_map(|[u, w]| [[u, w.min(a)], [u.max(z), w]])
            .filter(|[u, w]| w - u > 0.05)
            .collect();
    }
    left
}

/// Arches, posts, or trim of a row's openings.
fn dress(b: &mut Builder, f: &Frame, r: &Row, [a, z]: [f32; 2], s: &Skins, d: Detail) {
    const STEPS: u32 = 12;
    let step = (z - a) / r.n.max(1) as f32;
    // Windows from afar lie flat before the wall.
    let front = if d == Detail::Near { 0.0 } else { 0.05 };
    for i in 0..r.n {
        let o = Opening::new(
            a + (i as f32 + 0.5) * step,
            r.w,
            r.v[0],
            r.v[1] - r.v[0],
            Fill::Void,
        );
        if r.rise <= 0.0 {
            if !r.posts {
                surround(b, f, &o, s.trim);
            }
            continue;
        }
        let half = Vec2::new(r.w / 2.0, r.rise);
        let spring = Vec2::new((o.u0 + o.u1) / 2.0, o.v1 - r.rise);
        let on = |k: u32, wide: f32| {
            let turn = Vec2::from_angle(std::f32::consts::PI * k as f32 / STEPS as f32);
            spring + turn * (half + wide)
        };
        for k in 0..STEPS {
            let (p, q) = (on(k, 0.0), on(k + 1, 0.0));
            let u = if k < STEPS / 2 { o.u1 } else { o.u0 };
            let corner = Vec2::new(u, o.v1);
            let ids = [corner, q, p].map(|w| {
                let at = f.at(w.x, w.y, front);
                b.vertex(at, f.n, f.r.extend(1.0), w, s.wall.color)
            });
            b.indices(s.wall.mat, &ids);
            let (g, h) = (on(k, 0.28), on(k + 1, 0.28));
            let out = front + 0.04;
            b.quad(s.trim, [p, g, h, q].map(|w| f.at(w.x, w.y, out)));
            if d == Detail::Near {
                let [p0, q0] = [p, q].map(|w| f.at(w.x, w.y, 0.0));
                let [p1, q1] = [p, q].map(|w| f.at(w.x, w.y, -r.recess));
                b.shaded(170, |b| b.quad(s.wall, [p0, q0, q1, p1]));
            }
        }
    }
    if r.posts {
        let wide = (step - r.w) / 2.0;
        for i in 0..=r.n {
            let u = a + i as f32 * step;
            let (g, h) = ((u - wide).max(a), (u + wide).min(z));
            b.bar(s.trim, f, g, h, r.v[0], r.v[1], 0.0, 0.16, skip::BACK);
        }
        let v = r.v[1];
        b.bar(s.trim, f, a, z, v, v + 0.45, 0.0, 0.2, skip::BACK);
    }
}

/// Draws what stands on a tower, with the foot at `at`.
fn crown(c: &Ctx, b: &mut Builder, t: &Top, at: Vec3, turn: f32, s: &Skins, d: Detail) {
    let [half, high] = t.size;
    let up = Vec3::Z;
    let sides = if d == Detail::Near { 28 } else { 12 };
    let round = |i: u32, r: f32| {
        let a = std::f32::consts::TAU * i as f32 / sides as f32;
        at + Vec2::from_angle(a).extend(0.0) * r
    };
    let steel = Skin::new(c.palette.paint, rgb(0xb4b8ba));
    match t.kind {
        Crown::Mast => {
            if d != Detail::Far {
                b.tube(steel, at, at + up * high, half, half * 0.5, 6, false);
            }
        }
        Crown::Disc => {
            let ring: Vec<Vec2> = (0..sides).map(|i| round(i, half).truncate()).collect();
            b.band(s.trim, &ring, at.z, at.z + high);
            let slab = polygon(&ring);
            b.floor(s.trim, &slab, at.z + high, true);
            b.floor(s.trim.shaded(0.75), &slab, at.z, false);
        }
        Crown::Dome => {
            let rows = sides / 4;
            let point = |i: u32, k: u32| {
                let a = std::f32::consts::FRAC_PI_2 * k as f32 / rows as f32;
                round(i, half * a.cos()) + up * (high * a.sin())
            };
            let white = Skin::new(c.palette.paint, rgb(0xe4e6e6));
            for k in 0..rows {
                for i in 0..sides {
                    let (p, q) = (point(i, k), point(i + 1, k));
                    let (r, g) = (point(i + 1, k + 1), point(i, k + 1));
                    if k + 1 == rows {
                        b.tri(white, [p, q, g]);
                    } else {
                        b.quad(white, [p, q, r, g]);
                    }
                }
            }
        }
        Crown::Lantern => {
            let axis = Vec2::from_angle(turn);
            let corner = |i: usize, r: f32, z: f32| {
                let (x, y) = [(-r, -r), (r, -r), (r, r), (-r, r)][i % 4];
                at + (axis * x + axis.perp() * y).extend(z)
            };
            let small = half * 0.72;
            let glass = c.palette.glass(Glass::Blue);
            for i in 0..4 {
                let low = [corner(i, half, 0.0), corner(i + 1, half, 0.0)];
                let top = [corner(i + 1, small, high), corner(i, small, high)];
                b.quad(glass, [low[0], low[1], top[0], top[1]]);
                b.tube(steel, low[0], top[1], 0.12, 0.12, 6, false);
                b.tube(steel, top[1], top[0], 0.12, 0.12, 6, false);
                if d == Detail::Near {
                    for k in 1..5 {
                        let w = k as f32 / 5.0;
                        let (p, q) = (low[0].lerp(top[1], w), low[1].lerp(top[0], w));
                        b.tube(steel, p, q, 0.05, 0.05, 4, false);
                        let (p, q) = (low[0].lerp(low[1], w), top[1].lerp(top[0], w));
                        b.tube(steel, p, q, 0.05, 0.05, 4, false);
                    }
                }
            }
            let lid = [0, 1, 2, 3].map(|i| corner(i, small, high));
            b.quad(glass, lid);
        }
    }
}

/// Limestone around a window, with a sill.
fn surround(b: &mut Builder, f: &Frame, o: &Opening, s: Skin) {
    const WIDE: f32 = 0.17;
    let (a, z) = (o.u0 - WIDE, o.u1 + WIDE);
    let sides = skip::BACK | skip::CAPS;
    b.bar(s, f, a, o.u0, o.v0, o.v1, 0.0, 0.03, sides);
    b.bar(s, f, o.u1, z, o.v0, o.v1, 0.0, 0.03, sides);
    b.bar(s, f, a, z, o.v1, o.v1 + 0.24, 0.0, 0.04, skip::BACK);
    b.bar(
        s,
        f,
        a - 0.05,
        z + 0.05,
        o.v0 - 0.16,
        o.v0,
        0.0,
        0.09,
        skip::BACK,
    );
}

/// Main door in a frame of limestone, with a lantern on each side.
fn portal(c: &Ctx, b: &mut Builder, f: &Frame, u: f32, v: f32, s: &Skins, d: Detail) {
    let (half, high) = (1.0, 2.6);
    let top = v + high + 0.9;
    let deep = 0.4;
    for k in [-1.0f32, 1.0] {
        let (a, z) = (u + k * half, u + k * (half + 0.65));
        b.bar(
            s.trim,
            f,
            a.min(z),
            a.max(z),
            v - 0.4,
            top,
            0.0,
            deep,
            skip::BACK,
        );
    }
    b.bar(
        s.trim,
        f,
        u - half,
        u + half,
        v + high,
        top,
        0.0,
        deep,
        skip::BACK,
    );
    let wide = half + 0.8;
    b.bar(
        s.trim,
        f,
        u - wide,
        u + wide,
        top,
        top + 0.25,
        0.0,
        deep + 0.1,
        skip::BACK,
    );
    let door = Opening::new(
        u,
        2.0 * half - 0.04,
        v,
        high - 0.02,
        Fill::GlassDoor(rgb(0x4a3524)),
    );
    let near = f.moved(0.0, 0.0, 0.02);
    facades::punched(
        b,
        c.palette,
        &near,
        s.trim,
        [u - half - 0.1, u + half + 0.1, v - 0.01, v + high + 0.1],
        &[door],
        if d == Detail::Near { Detail::Middle } else { d },
    );
    if d == Detail::Near {
        let front = f.moved(0.0, 0.0, deep);
        for k in [-1.0f32, 1.0] {
            let at = facades::wall_lamp(
                b,
                c.palette,
                &front,
                u + k * (half + 0.33),
                v + 2.1,
                rgb(0x2a2622),
            );
            if d == c.finest && k > 0.0 {
                c.point(at, [1.0, 0.82, 0.6], 60.0, 9.0);
            }
        }
    }
}

/// Stack of sandstone under a small gable of tiles.
#[allow(clippy::too_many_arguments)]
fn chimney(
    c: &Ctx,
    b: &mut Builder,
    at: Vec2,
    axis: Vec2,
    [wide, deep]: [f32; 2],
    [foot, top]: [f32; 2],
    s: &Skins,
    d: Detail,
) {
    let rect = Rect {
        center: at,
        axis,
        half: Vec2::new(wide, deep) / 2.0,
    };
    let ring = rect.corners();
    b.band(s.wall, &ring, foot, top - 0.9);
    let wide = Rect {
        half: rect.half + 0.08,
        ..rect
    };
    b.band(s.trim, &wide.corners(), top - 0.9, top - 0.65);
    b.floor(s.trim, &polygon(&wide.corners()), top - 0.65, true);
    b.band(s.wall, &ring, top - 0.65, top - 0.35);
    if d == Detail::Near {
        // Smoke leaves through dark openings below the cap.
        for i in 0..4 {
            let (a, z) = (ring[i], ring[(i + 1) % 4]);
            let f = Frame::wall(a.extend(top - 0.62), z.extend(top - 0.62));
            let len = a.distance(z);
            b.rect(c.palette.void, &f, len * 0.25, len * 0.75, 0.0, 0.24, 0.01);
        }
    }
    let roof = roofs::Pitched {
        roof: s.tile,
        gable: s.wall,
        trim: s.trim,
        pitch: 0.6,
        overhang: 0.1,
        hip: false,
        gutter: None,
        braces: false,
        street: Sides::default(),
        seen: Sides::default(),
    };
    roofs::pitched(b, &rect.along(), top - 0.35, &roof, d);
}
