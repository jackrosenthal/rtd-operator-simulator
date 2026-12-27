//! Northwest of Chestnut Place: the canopy where the FreeRide starts, the
//! walk and the drive beside the canopy, and what stands there.
//!
//! Places are in meters along `a`, northeast beside the drive, and `v`, away
//! from the drive toward the light rail tracks.

mod canopy;
pub(crate) mod paving;
mod yard;

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Building, Prop, PropKind};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::surface::freeride::ORIGIN;
use rtd_world::surface::{TileSurface, freeride as ground};

use super::high_block::{HighBlock, Standing};
use super::platforms::{high_block, railing};
use crate::Placed;
use crate::kit::{
    Builder, Color, Frame, Rng, Skin, WHITE, bounding_box, contains, rgb, ring, shade,
};
use crate::palette::Palette;
use crate::props::{
    Item, PlatformHead, Rest, RestKind, Site, ground as ground_at, lamp_post, plant,
};
use crate::streets::Streets;
use crate::trees::Species;

const TURN: f32 = 50.0 * PI / 180.0;

const WHITE_STEEL: Color = rgb(0xe6e6e1);
/// Tint of the walk's concrete.
pub(super) const CONCRETE: Color = rgb(0xd8dfee);
const BLACK: Color = rgb(0x1c1e20);

/// Feet of the canopy's posts, along the drive and along the tracks.
const POSTS: [[[f32; 2]; 7]; 2] = [
    [
        [-11.9, 3.1],
        [-7.43, 2.62],
        [-2.97, 2.13],
        [1.5, 1.65],
        [5.97, 1.17],
        [10.43, 0.68],
        [14.9, 0.2],
    ],
    [
        [-12.4, 6.85],
        [-8.05, 7.39],
        [-3.7, 7.93],
        [0.65, 8.47],
        [5.0, 9.02],
        [9.35, 9.56],
        [13.7, 10.1],
    ],
];

/// Slim lamps with two round heads, along Track 11.
const LAMPS: [[f32; 2]; 5] = [
    [21.5, 10.65],
    [38.1, 12.8],
    [51.6, 14.6],
    [65.3, 16.3],
    [78.9, 18.1],
];

/// Feet of the masts for Track 11's wire, which spans the canopy.
const MASTS: [[f32; 2]; 2] = [[-22.9, 11.7], [28.7, 12.2]];

/// World position of a place.
fn world(q: Vec2) -> Vec2 {
    ground::world(q.as_dvec2()).as_vec2()
}

/// Place of a world position.
pub(crate) fn place(p: Vec2) -> Vec2 {
    ground::place(p.as_dvec2()).as_vec2()
}

/// The walk, the drive, and the planters, up to the tracks.
fn covers(q: Vec2) -> bool {
    let walk = (-46.0..92.0).contains(&q.x) && q.y > -12.0 - q.x.max(0.0) * 0.12;
    let platform = (92.0..ground::PLATFORM[1] as f32).contains(&q.x)
        && q.y > rail_side(q.x) - ground::PLATFORM_WIDTH as f32;
    (walk || platform) && q.y < rail_side(q.x)
}

/// Edge of Track 11's platform.
fn rail_side(a: f32) -> f32 {
    12.85 + (a - 10.0) * 0.127
}

/// Middle of Track 11 in aerial photos.
fn track_11(a: f32) -> f32 {
    10.15 + (a + 14.0) * 0.126
}

/// Moves a place measured from aerial photos to where the place stands beside
/// the map's Track 11, which lies about a meter off.
fn beside_track(s: &Site, q: Vec2) -> Vec2 {
    let real = track_11(q.x);
    let map = s.streets.tracks(world(Vec2::new(q.x, real)), 5.0);
    let shift = map
        .first()
        .map_or(0.0, |t| place(t.point.truncate()).y - real);
    q + Vec2::Y * shift
}

/// Whether a point lies by the platforms of Tracks 11 and 12.
pub(crate) fn platforms(p: Vec2) -> bool {
    let q = place(p);
    (-24.0..125.0).contains(&q.x) && (0.0..14.0).contains(&(q.y - rail_side(q.x) + 3.0))
}

/// Whether a mast stands where [`masts`] has the real ones.
pub(crate) fn replaces_mast(p: Vec2) -> bool {
    let q = place(p);
    (-35.0..50.0).contains(&q.x) && (q.y - track_11(q.x)).abs() < 4.0
}

pub(crate) fn masts(s: &Site) -> Vec<Vec2> {
    if TileId::containing(ORIGIN) != s.input.tile.id {
        return Vec::new();
    }
    MASTS
        .map(|q| world(beside_track(s, Vec2::from(q))))
        .to_vec()
}

/// Whether this model draws a building: the canopy, sheds, and shafts, which
/// scans took for buildings.
pub(super) fn replaces(b: &Building) -> bool {
    let (c, _, half) = bounding_box(&ring(&b.footprint.outer));
    let q = place(c);
    b.name.is_none()
        && b.height < 9.0
        && half.max_element() < 20.0
        && (-24.0..122.0).contains(&q.x)
        && (-6.0..rail_side(q.x) + 8.0).contains(&q.y)
        && (q.x < 88.0 || q.y > rail_side(q.x) - 14.0)
}

/// Whether this model has what a survey put there.
pub(crate) fn clears(p: &Prop) -> bool {
    let known = matches!(
        p.kind,
        PropKind::Tree { .. }
            | PropKind::Bench
            | PropKind::Bollard
            | PropKind::BusShelter
            | PropKind::StreetLight
            | PropKind::TrashCan
    );
    known && inside(p)
}

pub(super) fn inside(p: &Prop) -> bool {
    covers(place(Vec2::new(p.pos[0], p.pos[1])))
}

/// Whether a wall of the map goes around one of the planters.
pub(crate) fn beds(wall: &[Vec3]) -> bool {
    let middle = wall.iter().map(|p| p.truncate()).sum::<Vec2>() / wall.len() as f32;
    covers(place(middle)) && wall.iter().all(|p| middle.distance(p.truncate()) < 12.0)
}

/// Everything in the axes of `a` and `v`, above the walk.
struct Yard<'a> {
    levels: [Builder; 3],
    pal: &'a Palette,
}

impl Yard<'_> {
    /// Draws one thing in the finest `n` levels.
    fn draw(&mut self, n: usize, z: f32, f: impl Fn(&mut Builder, &Palette, usize)) {
        for (i, b) in self.levels.iter_mut().take(n).enumerate() {
            let from = b.mark();
            f(b, self.pal, i);
            b.raise(from, |_| z);
        }
    }
}

pub(super) fn build(s: &mut Site) {
    if TileId::containing(ORIGIN) != s.input.tile.id {
        return;
    }
    let base = s.ground(world(Vec2::new(2.0, 3.0)), 1581.0);
    let ground = |s: &Site, q: Vec2| s.ground(world(q), base) - base;
    let lib = s.lib;
    let mut y = Yard {
        levels: Default::default(),
        pal: &lib.palette,
    };
    y.draw(3, 0.0, |b, p, level| canopy::FREERIDE.build(b, p, level));
    // Middle of the vault over Track 11's far ramp, and the track's direction.
    let (middle, along) = (Vec2::new(113.0, 20.7), 0.134);
    let z = ground(s, middle);
    y.draw(3, z, |b, p, level| {
        let mut vault = Builder::new();
        canopy::TRACK_11.build(&mut vault, p, level);
        let turn = Quat::from_rotation_z(along);
        b.merge(
            &vault,
            Affine3A::from_rotation_translation(turn, middle.extend(0.0)),
        );
    });
    yard::build(s, &mut y, &ground);
    track_side(s, &mut y);
    guard(s);
    lights(s, base);
    let turn = Affine3A::from_quat(Quat::from_rotation_z(TURN));
    let lods = y.levels.map(|b| {
        let mut out = Builder::new();
        out.merge(&b, turn);
        out.finish()
    });
    s.out.meshes.push(Placed {
        lods: crate::chunks::lods(lods.into_iter().zip([55.0, 190.0, 900.0])),
        origin: ORIGIN.extend(base.into()),
        cast_shadows: true,
    });
}

/// Lamps under the canopy shine up at the fabric, which spreads the light.
fn lights(s: &mut Site, base: f32) {
    let far = [[108.0, 21.0], [115.5, 22.8]];
    for q in [[-8.5, 5.4], [-1.0, 5.5], [6.5, 5.6], [13.5, 5.6]]
        .into_iter()
        .chain(far)
    {
        let at = world(q.into()).extend(base + 3.8);
        s.light(Light::point(at.as_dvec3(), kelvin(4200.0), 420.0, 13.0));
    }
    for q in LAMPS {
        let q = world(beside_track(s, q.into()));
        let at = q.extend(s.ground(q, base));
        let item = Item::Platform {
            color: 0xe8eae8,
            head: PlatformHead::Discs,
        };
        lamp_post(s, item, at, TURN);
    }
}

/// Beside Track 11, where the landing of a high block ends, and which way along
/// `a` a train there goes.
const BLOCKS: [(f32, f32, HighBlock); 2] = [
    (
        7.6,
        -1.0,
        HighBlock {
            railing: HighBlock::PALE,
            ..HighBlock::PLAIN
        },
    ),
    (
        104.6,
        1.0,
        HighBlock {
            landing: 3.2,
            ramp: 6.8,
            door: 1.1,
            railing: HighBlock::PALE,
            ..HighBlock::PLAIN
        },
    ),
];

/// The ramps to a car's floor beside Track 11.  With each come the edge of the
/// platform where the landing ends, in the axes of the yard, and the way of the
/// trains.
fn track_ramps(streets: &Streets, surface: &TileSurface) -> Vec<(Standing, Vec3, f32)> {
    let one =
        |&(a, way, block): &(f32, f32, HighBlock)| track_ramp(streets, surface, a, way, block);
    BLOCKS.iter().filter_map(one).collect()
}

fn track_ramp(
    streets: &Streets,
    surface: &TileSurface,
    a: f32,
    way: f32,
    block: HighBlock,
) -> Option<(Standing, Vec3, f32)> {
    let height = |q: Vec2, near: f32| ground_at(surface, world(q), near);
    let base = height(Vec2::new(2.0, 3.0), 1581.0);
    let edge = |a: f32| {
        let q = world(Vec2::new(a, rail_side(a)));
        let t = *streets.tracks(q, 5.0).first()?;
        let v = place(t.point.truncate()).y - ground::EDGE as f32 - 0.01;
        let q = Vec2::new(a, v);
        Some(q.extend(height(q - Vec2::Y * 0.05, base) - base + 0.008))
    };
    let (p, q) = (edge(a)?, edge(a + 2.6 * way)?);
    let turn = Quat::from_rotation_z(TURN);
    let lead = (turn * (p - q).with_z(0.0).normalize()).truncate();
    let to_track = lead.perp() * -way;
    let ramp = Standing {
        corner: (world(p.truncate()) - to_track * 0.02).extend(base + p.z - 0.01),
        lead,
        to_track,
        block,
    };
    Some((ramp, p, way))
}

/// The same ramps, on the tile where they stand.
pub(super) fn ramps(tile: TileId, streets: &Streets, surface: &TileSurface) -> Vec<Standing> {
    if TileId::containing(ORIGIN) != tile {
        return Vec::new();
    }
    let ramps = track_ramps(streets, surface);
    ramps.into_iter().map(|r| r.0).collect()
}

fn track_side(s: &mut Site, y: &mut Yard) {
    for (ramp, p, way) in track_ramps(s.streets, s.input.surface) {
        let f = ramp.frame(s);
        high_block(s, &f, ramp.block);
        let q = p.truncate() + Vec2::new(-0.06 * way, -0.75);
        let turn = 0.1 + if way > 0.0 { PI } else { 0.0 };
        y.draw(2, p.z, |b, pal, level| yard::access(b, pal, q, turn, level));
    }
}

/// Railing where the end of Track 11's platform stands above the plaza.
fn guard(s: &mut Site) {
    const FROM: f32 = 104.2;
    let to = ground::PLATFORM[1] as f32 - 0.12;
    let edge = |a: f32| {
        let q = world(Vec2::new(a, rail_side(a)));
        let t = *s.streets.tracks(q, 5.0).first()?;
        Some((place(t.point.truncate()).y - ground::EDGE as f32, t.point.z))
    };
    let at = |a: f32, back: f32| {
        let (v, z) = edge(a)?;
        let q = world(Vec2::new(a, v - back));
        Some(s.local(q.extend(s.ground(q, z))))
    };
    let back = ground::PLATFORM_WIDTH as f32 - 0.12;
    let mut line: Vec<Vec3> = (0..=5)
        .filter_map(|i| at(FROM + (to - FROM) * i as f32 / 5.0, back))
        .collect();
    line.extend(at(to, 0.5));
    for w in line.windows(2) {
        let pal = &s.lib.palette;
        railing(&mut s.near, &mut s.far, pal, WHITE_STEEL, w[0], w[1]);
    }
}

/// Warning strip whose tiles faded unevenly, and are dirty along the edges.
pub(super) fn worn_strip(b: &mut Builder, p: &Palette, q: [Vec3; 4]) {
    let (long, wide) = (q[0].distance(q[1]), q[0].distance(q[3]));
    let n = (long / 0.61).round().max(1.0) as u32;
    let edge = (0.09 / wide).min(0.3);
    let at = |s: f32, t: f32| q[0].lerp(q[1], s).lerp(q[3].lerp(q[2], s), t);
    let normal = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(Vec3::Z);
    let tangent = (q[1] - q[0]).normalize_or(Vec3::X).extend(1.0);
    let mut rng = Rng::at(q[0].x, q[0].y);
    for i in 0..n {
        let tone = rng.range(0.9, 1.0);
        let base = b.vertex_count() as u32;
        for (t, dirt) in [(0.0, 0.8), (edge, 1.0), (1.0 - edge, 1.0), (1.0, 0.74)] {
            for k in [i, i + 1] {
                let s = k as f32 / n as f32;
                let color = shade(WHITE, tone * dirt * rng.range(0.93, 1.0));
                let uv = Vec2::new(s * long, t * wide) / crate::paving::TILE;
                b.vertex(at(s, t), normal, tangent, uv, color);
            }
        }
        let idx: Vec<u32> = (0..3)
            .flat_map(|r| [0, 1, 3, 0, 3, 2].map(|k| base + 2 * r + k))
            .collect();
        b.indices(p.tactile, &idx);
    }
}

/// Dark steel shoe where a post meets the walk.
fn post_foot(b: &mut Builder, q: Vec2, sides: u32) {
    let shoe = Skin::new(Surface::MetalBrushed.into(), rgb(0x77787a));
    b.tube(
        shoe,
        q.extend(-0.2),
        q.extend(0.24),
        0.128,
        0.128,
        sides,
        true,
    );
}
