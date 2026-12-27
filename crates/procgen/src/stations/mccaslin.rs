//! US 36 & McCaslin Station: the walk between the roadways of McCaslin
//! Boulevard, with gate F at the south end, gate G at the north end, and an arch
//! over the bridge.
//!
//! Positions come from the aerial photos of 2022, in meters east and north of
//! `ORIGIN`.

use std::f32::consts::PI;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Prop, PropKind};
use rtd_render::Surface;
use rtd_world::Obstacle;
use rtd_world::surface::{Ground, TileSurface};

use crate::kit::{Builder, Color, Skin, contains, polygon, rgb, ring, triangulate};
use crate::props::{Item, Site, galvanized, lamp_post};

const ORIGIN: Vec2 = Vec2::new(-14_124.294, 22_785.718);

/// Edges of the island from south to north.  Walls stand on the ranges of `WALLS`,
/// and the rest has a curb.
const WEST: [[f32; 2]; 21] = [
    [-40.5, -87.0],
    [-42.0, -80.0],
    [-41.6, -70.0],
    [-39.8, -62.5],
    [-35.8, -53.0],
    [-33.2, -45.0],
    [-31.7, -36.0],
    [-30.9, -26.0],
    [-30.1, -21.0],
    [-28.4, -10.7],
    [-26.9, -0.4],
    [-24.4, 15.0],
    [-22.2, 28.0],
    [-21.4, 35.0],
    [-20.9, 38.0],
    [-19.6, 45.0],
    [-18.6, 59.0],
    [-17.3, 72.0],
    [-15.5, 79.0],
    [-13.4, 84.0],
    [-12.0, 87.0],
];
const EAST: [[f32; 2]; 22] = [
    [-40.5, -87.0],
    [-37.9, -81.5],
    [-35.0, -75.0],
    [-33.0, -70.0],
    [-31.4, -60.0],
    [-30.8, -52.0],
    [-29.8, -45.0],
    [-28.3, -37.0],
    [-27.4, -29.0],
    [-26.2, -21.0],
    [-24.2, -9.0],
    [-22.7, 0.0],
    [-20.3, 14.0],
    [-17.9, 29.0],
    [-16.6, 37.0],
    [-15.3, 41.0],
    [-13.3, 47.0],
    [-11.5, 53.0],
    [-10.2, 60.0],
    [-9.9, 65.0],
    [-9.7, 79.0],
    [-12.0, 87.0],
];
const WALLS: [[f32; 2]; 2] = [[-80.0, 59.0], [-60.0, 79.0]];
/// Meters over which a wall slopes down to the ground at each end.
const SLOPE: f32 = 4.0;
const WALL: f32 = 0.9;
const CURB: f32 = 0.15;

/// Concrete barriers along the westbound off-ramp, each with the road on the
/// left.
const RAMP_WALLS: [&[[f32; 2]]; 2] = [
    &[[81.1, 30.2], [100.4, 12.9], [115.1, -0.6], [120.2, -4.2]],
    &[
        [129.6, 3.6],
        [123.7, 9.2],
        [108.8, 22.6],
        [94.0, 36.2],
        [86.7, 43.0],
        [78.8, 49.7],
        [71.1, 56.1],
        [63.1, 62.2],
        [58.8, 64.8],
        [52.9, 67.9],
        [48.6, 70.0],
        [43.8, 72.7],
        [39.3, 75.3],
        [35.1, 77.8],
        [27.6, 83.3],
        [21.5, 90.1],
        [18.5, 95.2],
        [16.7, 98.6],
        [15.5, 101.3],
        [13.9, 104.3],
    ],
];
/// Elevation of that ramp, within about a meter.
const RAMP: f64 = 1676.0;

/// Half cross sections of the walls beside the island and beside the ramp:
/// distances from the middle and heights, from the foot to the top.
const GROOVED: [[f32; 2]; 13] = [
    [0.25, -0.2],
    [0.25, 0.14],
    [0.2, 0.18],
    [0.18, 0.58],
    [0.16, 0.59],
    [0.16, 0.61],
    [0.18, 0.62],
    [0.18, 0.7],
    [0.16, 0.71],
    [0.16, 0.73],
    [0.18, 0.74],
    [0.18, 0.87],
    [0.15, 0.9],
];
const GROOVED_FAR: [[f32; 2]; 3] = [[0.25, -0.2], [0.19, 0.2], [0.17, 0.9]];
const PLAIN: [[f32; 2]; 4] = [[0.3, -0.2], [0.3, 0.08], [0.18, 0.33], [0.1, 0.9]];

/// Elevation of the roadways, for places which the tile does not reach.
const ROAD: [[f32; 2]; 9] = [
    [-87.0, 1677.2],
    [-60.0, 1678.1],
    [-45.0, 1678.6],
    [-28.0, 1679.1],
    [0.0, 1679.4],
    [28.0, 1679.25],
    [45.0, 1678.8],
    [60.0, 1678.3],
    [87.0, 1677.3],
];

/// The walk is red up to here, and tan at the gates.
const RED: f32 = 60.0;

/// Middles between the feet of the arch.
const FEET: [Vec2; 2] = [Vec2::new(-29.45, -31.1), Vec2::new(-19.1, 35.5)];
const RISE: f32 = 12.8;
/// Half the distance between the two pipes at the feet and at the crown.
const APART: [f32; 2] = [2.0, 0.55];
const PIPE: f32 = 0.3;
/// Plates which hold the cables, on the west wall from north to south.
const HOLDS: ([f32; 2], [f32; 2], usize) = ([-21.9, 30.4], [-0.83, -5.13], 12);

/// Concrete pavement where buses stop: points on both sides, along the street.
const STANDS: [&[[[f32; 2]; 2]]; 2] = [
    &[
        [[-31.2, -60.9], [-24.3, -61.3]],
        [[-32.0, -66.0], [-25.0, -66.0]],
        [[-32.9, -70.0], [-25.9, -70.0]],
        [[-34.9, -75.0], [-27.6, -76.5]],
        [[-37.0, -83.2], [-31.0, -86.7]],
    ],
    &[
        [[-24.6, 59.7], [-18.7, 59.5]],
        [[-24.2, 66.0], [-18.0, 66.0]],
        [[-23.4, 72.0], [-17.4, 72.0]],
        [[-22.2, 79.2], [-15.6, 79.0]],
        [[-20.1, 90.1], [-14.6, 81.8]],
    ],
];

/// Islands between the ramps, and medians beyond the crossovers: beds of tan
/// gravel.  The outlines reach into the lanes.
const BEDS: [&[[f32; 2]]; 6] = [
    &[
        [-25.0, 138.5],
        [-17.0, 112.0],
        [-26.0, 92.0],
        [-33.5, 65.5],
        [-38.0, 68.0],
        [-56.0, 83.0],
        [-45.0, 89.0],
        [-30.0, 106.0],
        [-28.0, 122.0],
    ],
    &[
        [3.0, 121.0],
        [6.0, 113.0],
        [13.0, 94.0],
        [32.5, 70.0],
        [15.0, 67.0],
        [6.0, 60.0],
        [5.5, 88.0],
        [-1.5, 111.0],
    ],
    &[
        [-97.0, -79.5],
        [-80.0, -76.0],
        [-59.0, -65.5],
        [-56.5, -90.0],
        [-52.0, -112.0],
        [-57.0, -119.0],
        [-70.0, -98.5],
    ],
    &[
        [-15.0, -62.0],
        [-4.0, -74.0],
        [9.0, -80.0],
        [-10.0, -88.5],
        [-22.0, -100.0],
        [-31.0, -128.5],
        [-33.5, -127.0],
        [-36.5, -113.0],
        [-24.0, -91.0],
    ],
    &[
        [-8.5, 135.0],
        [-3.0, 146.0],
        [1.0, 215.0],
        [-9.0, 215.0],
        [-13.0, 146.0],
    ],
    &[
        [-47.0, -137.5],
        [-43.0, -147.0],
        [-39.0, -192.0],
        [-42.0, -192.0],
        [-50.0, -158.0],
        [-49.5, -147.0],
    ],
];

/// Red paving at the tips of the islands.
const RED_TIPS: [&[[f32; 2]]; 13] = [
    &[
        [-25.0, 138.5],
        [-17.0, 112.0],
        [-27.0, 92.5],
        [-31.0, 95.5],
        [-37.0, 94.5],
        [-38.0, 97.0],
        [-28.5, 109.0],
        [-28.0, 122.0],
    ],
    &[[-56.0, 83.0], [-48.5, 86.0], [-48.0, 79.5]],
    &[[-37.0, 71.5], [-32.5, 71.5], [-33.5, 65.5]],
    &[
        [3.0, 121.0],
        [6.0, 113.0],
        [13.0, 94.0],
        [21.0, 81.0],
        [8.5, 81.5],
        [5.5, 81.0],
        [5.5, 88.0],
        [-1.5, 111.0],
    ],
    &[[33.0, 70.0], [25.0, 69.5], [25.0, 73.0], [27.0, 75.5]],
    &[[6.0, 61.5], [6.0, 67.5], [12.0, 67.5]],
    &[
        [-59.5, -65.5],
        [-61.5, -69.0],
        [-61.0, -83.0],
        [-66.0, -87.0],
        [-62.5, -100.0],
        [-64.5, -102.0],
        [-57.0, -119.0],
        [-52.0, -112.0],
        [-56.5, -90.0],
    ],
    &[[-97.0, -79.5], [-88.0, -78.5], [-88.0, -84.5]],
    &[
        [-23.5, -90.5],
        [-21.5, -90.0],
        [-20.0, -94.0],
        [-17.0, -94.0],
        [-22.0, -100.0],
        [-29.5, -128.5],
        [-31.0, -141.0],
        [-33.5, -127.0],
        [-36.5, -113.0],
    ],
    &[[9.0, -80.0], [1.0, -77.0], [1.0, -83.0]],
    &[[-15.0, -62.0], [-12.5, -66.5], [-17.0, -67.0]],
    &[[-8.5, 135.0], [-4.0, 146.0], [-12.0, 146.0]],
    &[[-46.0, -134.0], [-43.0, -147.2], [-49.0, -147.8]],
];

/// Red paving along the curbs of the islands.
const RED_RIMS: [&[[f32; 2]]; 11] = [
    &[[-36.0, 96.0], [-44.0, 88.0], [-49.0, 84.5]],
    &[[-49.0, 80.0], [-42.0, 74.0], [-36.0, 70.5]],
    &[[-29.0, 94.0], [-29.3, 88.0], [-32.0, 78.0], [-34.0, 71.0]],
    &[[7.0, 82.0], [7.4, 74.0], [7.4, 66.0]],
    &[[8.0, 66.2], [14.0, 68.5], [22.0, 70.3], [26.0, 70.6]],
    &[[19.5, 82.0], [26.5, 74.0]],
    &[
        [-89.0, -79.2],
        [-85.0, -78.8],
        [-75.0, -76.0],
        [-66.0, -71.5],
        [-60.0, -67.5],
    ],
    &[
        [-89.0, -82.5],
        [-78.0, -89.7],
        [-70.0, -96.7],
        [-63.0, -103.5],
    ],
    &[
        [-15.8, -65.0],
        [-16.8, -70.0],
        [-19.0, -80.0],
        [-22.7, -91.5],
    ],
    &[[-14.0, -65.5], [-8.0, -71.7], [2.0, -78.0]],
    &[[2.0, -81.5], [-9.0, -87.0], [-18.0, -94.5]],
];
const RIM: f32 = 1.6;

/// The same along the median south of the crossovers.
const MEDIAN_RIMS: [&[[f32; 2]]; 2] = [
    &[
        [-48.2, -146.6],
        [-48.6, -150.6],
        [-48.1, -157.7],
        [-47.4, -165.7],
        [-44.6, -171.4],
        [-41.7, -177.0],
        [-39.8, -182.8],
        [-38.8, -192.8],
        [-36.3, -220.8],
        [-33.8, -249.7],
    ],
    &[
        [-44.2, -146.0],
        [-42.7, -159.0],
        [-41.1, -175.0],
        [-39.3, -190.0],
    ],
];
const MEDIAN_RIM: f32 = 1.0;

/// Walks of plain concrete through the red paving.
const WALKS: [&[[f32; 2]]; 5] = [
    &[
        [-28.0, 119.3],
        [-22.8, 119.0],
        [-22.6, 114.0],
        [-25.0, 108.5],
        [-29.0, 103.0],
        [-28.0, 99.5],
        [-24.5, 98.0],
    ],
    &[
        [6.5, 111.8],
        [2.3, 110.8],
        [3.2, 106.0],
        [6.5, 97.0],
        [9.0, 91.0],
        [8.5, 87.0],
        [5.5, 86.0],
    ],
    &[
        [-57.0, -84.3],
        [-62.0, -85.5],
        [-61.0, -94.0],
        [-58.8, -103.0],
        [-57.0, -110.0],
        [-61.0, -114.0],
    ],
    &[
        [-26.0, -95.5],
        [-24.0, -97.5],
        [-27.0, -103.0],
        [-30.5, -109.0],
        [-32.5, -114.5],
        [-28.0, -117.0],
    ],
    &[
        [-23.6, -123.0],
        [-24.6, -136.0],
        [-24.9, -152.0],
        [-25.6, -165.0],
        [-27.0, -178.0],
    ],
];
const WALK: f32 = 2.6;

const LAMPS: [[f32; 2]; 4] = [[-13.7, 47.5], [-9.9, 76.0], [-34.6, -47.4], [-41.2, -75.0]];

/// Posts with the letters of the gates.
const FLAGS: [(&str, [f32; 2]); 2] = [("25052", [-33.9, -71.0]), ("25046", [-14.8, 75.3])];

fn world(p: impl Into<Vec2>) -> Vec2 {
    ORIGIN + p.into()
}

/// Reads a line of `(value, y)` at `y`.
fn read(points: impl Iterator<Item = [f32; 2]>, y: f32) -> f32 {
    let mut last: Option<[f32; 2]> = None;
    for [v, at] in points {
        if at >= y {
            return last.map_or(v, |[u, from]| u + (v - u) * (y - from) / (at - from));
        }
        last = Some([v, at]);
    }
    last.map_or(0.0, |l| l[0])
}

fn west(y: f32) -> f32 {
    read(WEST.into_iter(), y)
}

fn east(y: f32) -> f32 {
    read(EAST.into_iter(), y)
}

/// Whether the island is within `reach` meters, to the west or the east.
fn within(p: Vec2, reach: f32) -> bool {
    let q = p - ORIGIN;
    (west(q.y) - reach..east(q.y) + reach).contains(&q.x)
}

pub(crate) fn covers(p: Vec2) -> bool {
    within(p, 0.0)
}

/// Whether the island's walls take the place of a bridge's parapet, and the
/// bike lane beside them has no marks.
pub(crate) fn walled(p: Vec2) -> bool {
    (p.y - ORIGIN.y).abs() < 87.0 && within(p, 3.0)
}

/// Whether a crosswalk at `p` is red brick between white lines.
pub(crate) fn brick(p: DVec2) -> bool {
    p.distance(ORIGIN.as_dvec2()) < 190.0
}

/// Concrete slabs in the lanes at the gates.
pub(crate) fn concrete() -> impl Iterator<Item = [DVec2; 4]> {
    let slabs = STANDS.into_iter().flat_map(|s| s.windows(2));
    slabs.map(|w| [w[0][0], w[0][1], w[1][1], w[1][0]].map(|p| world(p).as_dvec2()))
}

/// Whether `p` lies on an island between the ramps, or on a median beside the
/// crossovers.
pub(crate) fn bed(p: DVec2) -> bool {
    let q = (p - ORIGIN.as_dvec2()).as_vec2();
    q.length() < 220.0 && BEDS.iter().any(|b| contains(&ring(b), q))
}

/// Paving of the islands from the bottom up, as convex pieces with a color.
pub(crate) fn paving() -> Vec<(Vec<DVec2>, Color)> {
    const BRICK: Color = rgb(0xd99a8c);
    const PLAIN: Color = rgb(0xe8dccb);
    let mut out = Vec::new();
    let mut add = |piece: Vec<Vec2>, color| {
        out.push((
            piece.into_iter().map(|p| world(p).as_dvec2()).collect(),
            color,
        ));
    };
    for tip in RED_TIPS {
        let (points, corners) = triangulate(&polygon(&ring(tip)));
        for t in corners.as_chunks::<3>().0 {
            add(t.map(|i| points[i as usize]).to_vec(), BRICK);
        }
    }
    let rims = RED_RIMS.iter().map(|&r| (r, RIM, BRICK));
    let median = MEDIAN_RIMS.iter().map(|&r| (r, MEDIAN_RIM, BRICK));
    let walks = WALKS.iter().map(|&w| (w, WALK, PLAIN));
    for (line, wide, color) in rims.chain(median).chain(walks) {
        let line = ring(line);
        for w in line.windows(2) {
            let side = (w[1] - w[0]).normalize_or_zero().perp() * wide / 2.0;
            add(
                vec![w[0] - side, w[1] - side, w[1] + side, w[0] + side],
                color,
            );
        }
        // Close the gaps outside of bends.
        for p in line.iter().take(line.len() - 1).skip(1) {
            let around = (0..8).map(|k| Vec2::from_angle(k as f32 * PI / 4.0));
            add(around.map(|d| *p + d * wide / 2.0).collect(), color);
        }
    }
    out
}

/// Whether the model has what the map put on the island, or the photos show only
/// shrubs, between the ramps.
pub(crate) fn replaces(p: &Prop) -> bool {
    let at = Vec2::new(p.pos[0], p.pos[1]);
    match p.kind {
        PropKind::Tree { .. } => (at.y - ORIGIN.y).abs() < 125.0 && within(at, 35.0),
        PropKind::StreetLight => covers(at),
        _ => false,
    }
}

/// Where the post with a gate's letter stands.
pub(super) fn flag(stop: &str) -> Option<Vec2> {
    let flag = FLAGS.iter().find(|f| f.0 == stop)?;
    Some(world(flag.1))
}

fn stands_in(tile: TileId, p: Vec2) -> bool {
    TileId::containing(p.as_dvec2()) == tile
}

/// Where the pavement begins beside the island at `y`, west and east: meters
/// from the island, and the elevation.
fn edges(surface: &TileSurface, y: f32) -> [[f32; 2]; 2] {
    let near = read(ROAD.iter().map(|&[y, z]| [z, y]), y);
    [(west(y), -0.4), (east(y), 0.4)].map(|(x, step)| {
        let found = (1..8).find_map(|k| {
            let d = step * k as f32;
            let hit = surface.at(world([x + d, y]).as_dvec2(), near.into(), 1.0)?;
            let z = hit.z as f32;
            let road = matches!(hit.ground, Ground::Road(_) | Ground::Gutter);
            (road && (z - near).abs() < 1.0).then_some([d.abs(), z])
        });
        found.unwrap_or([2.0, near])
    })
}

/// Elevations of the roadways beside the island at `y`, west and east.
fn roads(surface: &TileSurface, y: f32) -> [f32; 2] {
    edges(surface, y).map(|e| e[1])
}

/// A cross section of a wall.
struct Post {
    p: Vec2,
    /// To the right of the wall's direction.
    right: Vec2,
    /// Elevation of the road.
    z: f32,
    /// Share of the full height.
    tall: f32,
}

/// The wall on the west or the east side, from south to north.
fn wall(surface: &TileSurface, side: usize) -> Vec<Post> {
    let line = [west, east][side];
    let [from, to] = WALLS[side];
    let n = ((to - from) / 2.0).round() as usize;
    let post = |i: usize| {
        let y = from + (to - from) * i as f32 / n as f32;
        let p = Vec2::new(line(y), y);
        let way = Vec2::new(line(y + 1.0) - line(y - 1.0), 2.0).normalize();
        Post {
            p: world(p),
            right: -way.perp(),
            z: roads(surface, y)[side],
            tall: ((y - from).min(to - y) / SLOPE).clamp(0.02, 1.0),
        }
    };
    (0..=n).map(post).collect()
}

/// A barrier beside the ramp, with the road on the left.
fn ramp_wall(surface: &TileSurface, line: &[[f32; 2]]) -> Vec<Post> {
    const END: f32 = 1.0;
    let line: Vec<Vec2> = line.iter().map(|&p| world(p)).collect();
    let mut far = vec![0.0];
    for w in line.windows(2) {
        far.push(far[far.len() - 1] + w[0].distance(w[1]));
    }
    let len = far[far.len() - 1];
    let at = |s: f32| {
        let k = far.partition_point(|&d| d < s).clamp(1, line.len() - 1);
        line[k - 1].lerp(line[k], (s - far[k - 1]) / (far[k] - far[k - 1]))
    };
    let n = (len / 2.0).round() as usize;
    let post = |i: usize| {
        let s = len * i as f32 / n as f32;
        let p = at(s);
        let left = (at((s + 1.0).min(len)) - at((s - 1.0).max(0.0)))
            .normalize()
            .perp();
        let z = (1..10).find_map(|k| {
            let hit = surface.at((p + left * 0.3 * k as f32).as_dvec2(), RAMP, 2.0)?;
            let near = (hit.z - RAMP).abs() < 2.0;
            (near && matches!(hit.ground, Ground::Road(_) | Ground::Gutter)).then_some(hit.z as f32)
        })?;
        Some(Post {
            p,
            right: -left,
            z,
            tall: (s.min(len - s) / END).clamp(0.02, 1.0),
        })
    };
    (0..=n).filter_map(post).collect()
}

/// Two walls beside the island, and two beside the ramp.
fn walls(surface: &TileSurface) -> [Vec<Post>; 4] {
    let [left, right] = RAMP_WALLS.map(|line| ramp_wall(surface, line));
    [wall(surface, 0), wall(surface, 1), left, right]
}

pub(super) fn solids(tile: TileId, surface: &TileSurface) -> Vec<Obstacle> {
    if !near(tile) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for posts in walls(surface) {
        for w in posts.windows(2) {
            let [a, b] = w else { continue };
            if a.tall.min(b.tall) > 0.3 && stands_in(tile, a.p.midpoint(b.p)) {
                let z = [a.z.min(b.z) - 0.3, a.z.max(b.z) + WALL];
                out.push(super::solid(a.p, b.p, 0.22, z));
            }
        }
    }
    out
}

fn near(tile: TileId) -> bool {
    let ends = [WEST[0], WEST[WEST.len() - 1], [-24.0, 0.0]];
    ends.into_iter().any(|p| stands_in(tile, world(p)))
}

pub(super) fn build(site: &mut Site) {
    let tile = site.input.tile.id;
    if !near(tile) {
        return;
    }
    pave(site);
    for (i, posts) in walls(site.input.surface).into_iter().enumerate() {
        let [near, far]: [&[[f32; 2]]; 2] = match i {
            0 | 1 => [&GROOVED, &GROOVED_FAR],
            _ => [&PLAIN, &PLAIN],
        };
        barrier(site, &posts, near, true);
        barrier(site, &posts, far, false);
    }
    if stands_in(tile, FEET[0].midpoint(FEET[1]) + ORIGIN) {
        for fine in [true, false] {
            arch(site, fine);
        }
    }
    for p in LAMPS {
        let q = world(p);
        if stands_in(tile, q) {
            let z = floor(site.input.surface, p);
            lamp_post(site, Item::Acorn, q.extend(z), 0.0);
        }
    }
}

/// Elevation of the walk, which hides the ground below.
fn floor(surface: &TileSurface, [x, y]: [f32; 2]) -> f32 {
    let [a, b] = roads(surface, y);
    let t = (x - west(y)) / (east(y) - west(y)).max(0.1);
    let z = a + (b - a) * t.clamp(0.0, 1.0) + CURB;
    let ground = surface.at(world([x, y]).as_dvec2(), z.into(), 0.6);
    let ground = ground.map(|h| h.z as f32 + 0.03);
    ground.filter(|g| *g < z + 0.6).map_or(z, |g| g.max(z))
}

/// The slab with the curbs where no wall stands, and the pavement between the
/// island and the lanes.
fn pave(site: &mut Site) {
    const STEP: f32 = 2.0;
    const ACROSS: usize = 4;
    let red = Skin::new(Surface::Sidewalk.into(), rgb(0xdb9f90));
    let tan = Skin::new(Surface::Sidewalk.into(), rgb(0xf2d9bd));
    let curb = Skin::new(Surface::ConcreteWall.into(), rgb(0xe9dfcf));
    let asphalt = Skin::new(Surface::Asphalt.into(), rgb(0xf0ebe0));
    let concrete = Skin::new(Surface::ConcreteRoad.into(), rgb(0xf4f0e8));
    let end = WEST[0][1];
    let n = (-2.0 * end / STEP).round() as usize;
    for i in 0..n {
        let ys = [i, i + 1].map(|i| end + STEP * i as f32);
        let mid = (ys[0] + ys[1]) / 2.0;
        let c = world([(west(mid) + east(mid)) / 2.0, mid]);
        if !stands_in(site.input.tile.id, c) {
            continue;
        }
        let surface = site.input.surface;
        let rows = ys.map(|y| {
            [0, 1, 2, 3, 4].map(|k| {
                let x = west(y) + (east(y) - west(y)) * k as f32 / ACROSS as f32;
                site.local(world([x, y]).extend(floor(surface, [x, y])))
            })
        });
        // From the island on across the edge of the pavement, and down.
        let beside = ys.map(|y| {
            let found = edges(surface, y);
            [0, 1].map(|side| {
                let [d, z] = found[side];
                let (x, out) = [(west(y), -1.0), (east(y), 1.0)][side];
                [[0.0, 0.03], [d, 0.015], [d + 0.3, -0.04]]
                    .map(|[d, up]| site.local(world([x + out * d, y]).extend(z + up)))
            })
        });
        let skin = if mid.abs() < RED { red } else { tan };
        let down = Vec3::Z * (CURB + 0.2);
        for b in [&mut site.near, &mut site.far] {
            let mut flat = |skin: Skin, q: [Vec3; 4]| b.quad_uv(skin, q, q.map(Vec3::truncate));
            for k in 0..ACROSS {
                flat(
                    skin,
                    [rows[0][k], rows[0][k + 1], rows[1][k + 1], rows[1][k]],
                );
            }
            for side in [0, 1] {
                let [s, t] = [beside[0][side], beside[1][side]];
                let stand = STANDS[1 - side];
                let stops = (stand[0][0][1].abs()..stand[stand.len() - 1][0][1].abs())
                    .contains(&mid.abs())
                    && (mid > 0.0) == (side == 0);
                let skin = if stops { concrete } else { asphalt };
                for k in 0..2 {
                    let q = [s[k], s[k + 1], t[k + 1], t[k]];
                    flat(
                        skin,
                        if side == 1 {
                            q
                        } else {
                            [q[1], q[0], q[3], q[2]]
                        },
                    );
                }
            }
            let sides = [[rows[1][0], rows[0][0]], [rows[0][ACROSS], rows[1][ACROSS]]];
            for (side, [a, c]) in sides.into_iter().enumerate() {
                if !(WALLS[side][0]..WALLS[side][1]).contains(&mid) {
                    b.quad(curb, [a - down, c - down, c, a]);
                }
            }
        }
    }
}

/// Concrete wall with the same half cross section, from the foot up, on each side.
fn barrier(site: &mut Site, posts: &[Post], half: &[[f32; 2]], fine: bool) {
    let tile = site.input.tile.id;
    let back = half.iter().rev().map(|&[d, v]| [-d, v]);
    let profile: Vec<[f32; 2]> = half.iter().copied().chain(back).collect();
    let skin = Skin::new(Surface::ConcreteWall.into(), rgb(0xf6eee0));
    let origin = site.origin;
    let b = if fine { &mut site.near } else { &mut site.far };
    for w in posts.windows(2) {
        let [s, n] = w else { continue };
        if !stands_in(tile, s.p.midpoint(n.p)) {
            continue;
        }
        let at = |post: &Post, [d, v]: [f32; 2]| {
            let v = if v > 0.0 { v * post.tall } else { v };
            let p = (post.p + post.right * d).extend(post.z + v);
            (p.as_dvec3() - origin).as_vec3()
        };
        for e in profile.windows(2) {
            b.quad(skin, [at(s, e[0]), at(n, e[0]), at(n, e[1]), at(s, e[1])]);
        }
    }
}

/// Two leaning pipes with struts between, and cables down to the walls.
fn arch(site: &mut Site, fine: bool) {
    let [south, north] = FEET;
    let half = south.distance(north) / 2.0;
    let way = (north - south).normalize();
    let radius = (half * half + RISE * RISE) / (2.0 * RISE);
    let feet = FEET.map(|p| floor(site.input.surface, p.into()));
    // `x` runs from the middle toward the north foot.
    let at = |x: f32, side: f32| {
        let h = (radius * radius - x * x).max(0.0).sqrt() - (radius - RISE);
        let apart = APART[0] + (APART[1] - APART[0]) * h / RISE;
        let p = south.midpoint(north) + way * x - way.perp() * side * apart;
        let foot = feet[0] + (feet[1] - feet[0]) * (x / half + 1.0) / 2.0;
        (world(p), foot + h)
    };
    let holds: Vec<(f32, [Vec3; 2])> = (0..HOLDS.2)
        .map(|i| {
            let p = Vec2::from(HOLDS.0) + Vec2::from(HOLDS.1) * i as f32;
            let x = (p - south).dot(way) - half;
            // Across the walk from there.
            let y = p.y - 4.3 * way.x;
            let ends = [p, Vec2::new(east(y), y)];
            let z = [0, 1].map(|s| roads(site.input.surface, ends[s].y)[s] + WALL);
            let plate = |s: usize| site.local(world(ends[s]).extend(z[s]));
            (x, [plate(0), plate(1)])
        })
        .collect();
    let pipes = [-1.0, 1.0].map(|side| {
        move |x: f32| {
            let (p, z) = at(x, side);
            p.extend(z)
        }
    });
    let red = site.lib.palette.painted(rgb(0x96463b));
    let (n, sides) = if fine { (48, 14) } else { (14, 5) };
    let paths = pipes.map(|pipe| {
        let last = (half / radius).asin();
        let angle = |i: usize| last * (2.0 * i as f32 / n as f32 - 1.0);
        let mut path: Vec<Vec3> = (0..=n)
            .map(|i| site.local(pipe(radius * angle(i).sin())))
            .collect();
        for end in [0, n] {
            path[end].z -= 0.3;
        }
        path
    });
    let tops: Vec<[Vec3; 2]> = (holds.iter())
        .map(|h| pipes.map(|pipe| site.local(pipe(h.0))))
        .collect();
    let b = if fine { &mut site.near } else { &mut site.far };
    for path in &paths {
        b.pipe(red, path, PIPE, sides);
    }
    let along = way.extend(0.0);
    for ((_, plates), tops) in holds.iter().zip(&tops) {
        b.tube(red, tops[0], tops[1], 0.14, 0.14, sides / 2 + 1, false);
        for (plate, top) in plates.iter().zip(tops) {
            half_disc(b, red, *plate, along, Vec3::Z, if fine { 10 } else { 3 });
            if !fine {
                continue;
            }
            let hang = *top - Vec3::Z * (PIPE - 0.08);
            half_disc(b, red, hang, along, -Vec3::Z, 10);
            b.tube(
                galvanized(),
                *plate + Vec3::Z * 0.2,
                hang - Vec3::Z * 0.22,
                0.02,
                0.02,
                5,
                false,
            );
        }
    }
}

/// Upright half of a round plate, whose straight side runs `along`.
fn half_disc(b: &mut Builder, s: Skin, c: Vec3, along: Vec3, up: Vec3, n: usize) {
    const RADIUS: f32 = 0.34;
    let out = along.cross(up) * 0.03;
    let at = |i: usize| {
        let a = PI * i as f32 / n as f32;
        c + (along * a.cos() + up * a.sin()) * RADIUS
    };
    for i in 0..n {
        let [p, q] = [at(i), at(i + 1)];
        b.tri(s, [c + out, p + out, q + out]);
        b.tri(s, [c - out, q - out, p - out]);
        b.quad(s, [p + out, p - out, q - out, q + out]);
    }
}
