//! What covers the ground around the canopy: fields of brick and pavers,
//! concrete panels in the drive, and rubber along the rails.

use glam::{DVec2, Vec2};
use rtd_core::geo::TileId;
use rtd_render::{MaterialId, MeshData};
use rtd_world::surface::freeride::{self as ground, EDGE, ORIGIN, SLAB, world};
use rtd_world::surface::{Ground, SurfaceBuilder, Triangle};

use crate::drape::{Corner, Drape};
use crate::kit::{Color, polygon, rgb, triangulate};
use crate::paint::GroundMaterials;
use crate::paving;

/// Meters per repeat of the pavers.
const REPEAT: f32 = 2.4;
const LIFT: f32 = 0.0015;
const LINE: f32 = 0.004;

const RED: Color = rgb(0x9a7d6f);
const GRAY: Color = rgb(0x868a8c);
const PURPLE: Color = rgb(0x786a70);
const PINK: Color = rgb(0xa98674);
const TAN: Color = rgb(0xb19d82);
const MAUVE: Color = rgb(0x93878a);

/// Fields of pavers, by color.  Later fields cover earlier ones.
const FIELDS: [(Color, &[[f64; 2]]); 20] = [
    (
        GRAY,
        &[
            [-13.0, -4.0],
            [8.0, -6.0],
            [8.0, 12.4],
            [-2.6, 9.6],
            [-13.0, 7.6],
        ],
    ),
    (
        RED,
        &[
            [-77.0, -26.0],
            [-71.0, -26.0],
            [-62.0, -16.6],
            [-54.0, -6.2],
            [-50.0, -2.6],
            [-46.0, -1.2],
            [-24.0, -1.2],
            [-11.2, -2.6],
            [-8.7, -1.2],
            [-7.1, 1.5],
            [-5.2, 4.4],
            [-2.3, 6.9],
            [-0.2, 8.0],
            [-2.6, 9.7],
            [-14.0, 7.6],
            [-45.0, 4.4],
            [-56.0, 3.2],
            [-66.0, 1.0],
        ],
    ),
    (
        GRAY,
        &[
            [12.0, -6.5],
            [36.0, -9.0],
            [43.0, -6.0],
            [43.0, 9.5],
            [17.0, 5.95],
            [12.0, 5.3],
        ],
    ),
    (
        RED,
        &[
            [4.0, 2.6],
            [8.0, 0.9],
            [13.5, -0.8],
            [20.0, -2.0],
            [25.0, -2.7],
            [28.4, -2.5],
            [29.6, -1.0],
            [29.9, 1.5],
            [28.6, 4.5],
            [26.4, 7.1],
            [17.0, 5.95],
            [12.0, 5.4],
            [7.0, 4.2],
        ],
    ),
    (
        PURPLE,
        &[
            [31.6, -4.4],
            [36.0, -6.0],
            [43.0, -7.0],
            [43.0, 9.5],
            [29.2, 7.5],
            [31.4, 4.6],
            [32.0, 1.4],
            [31.2, -2.0],
        ],
    ),
    (
        PINK,
        &[
            [43.0, -9.0],
            [52.0, -8.0],
            [56.0, -5.0],
            [56.0, 2.0],
            [53.0, 6.0],
            [50.0, 10.4],
            [43.0, 9.5],
        ],
    ),
    (
        GRAY,
        &[[56.0, 2.0], [56.0, 11.2], [50.0, 10.4], [53.0, 6.0]],
    ),
    (
        TAN,
        &[
            [56.0, -5.0],
            [54.0, -9.5],
            [59.5, -15.5],
            [66.0, -10.0],
            [63.0, -2.0],
            [62.7, 4.0],
            [63.5, 12.2],
            [56.0, 11.2],
        ],
    ),
    (
        MAUVE,
        &[
            [66.0, -10.0],
            [72.0, -5.0],
            [74.0, 5.0],
            [76.0, 13.9],
            [63.5, 12.2],
            [62.7, 4.0],
            [63.0, -2.0],
        ],
    ),
    (
        GRAY,
        &[
            [72.0, -5.0],
            [66.0, -10.0],
            [74.5, -14.8],
            [78.0, -12.0],
            [76.0, -5.0],
            [76.6, 4.0],
            [76.0, 13.9],
            [74.0, 5.0],
        ],
    ),
    (
        PURPLE,
        &[
            [77.8, -11.8],
            [85.0, -11.4],
            [90.6, -11.4],
            [91.9, -9.4],
            [93.4, -5.4],
            [89.8, -8.2],
            [85.0, -10.6],
        ],
    ),
    (
        PINK,
        &[
            [77.8, -11.8],
            [85.0, -10.6],
            [89.8, -8.2],
            [93.4, -5.3],
            [97.8, 0.0],
            [100.0, 5.6],
            [98.9, 5.6],
            [90.9, 3.6],
            [87.9, 2.8],
            [87.4, 6.8],
            [86.9, 11.0],
            [86.8, 15.4],
            [76.0, 14.0],
            [76.6, 4.0],
            [76.0, -5.0],
        ],
    ),
    (
        PURPLE,
        &[
            [87.9, 4.5],
            [88.8, 7.4],
            [91.0, 12.1],
            [94.2, 16.4],
            [86.8, 15.4],
            [86.9, 11.0],
            [87.4, 6.8],
        ],
    ),
    (
        GRAY,
        &[
            [87.9, 2.7],
            [87.9, 4.5],
            [87.4, 6.8],
            [86.4, 9.6],
            [85.5, 11.5],
            [85.2, 8.0],
            [86.4, 4.6],
        ],
    ),
    (
        TAN,
        &[
            [87.9, 2.8],
            [90.9, 3.6],
            [98.9, 5.6],
            [100.7, 5.5],
            [101.6, 3.9],
            [104.8, 7.7],
            [106.7, 8.9],
            [108.4, 11.5],
            [111.1, 15.9],
            [112.7, 19.0],
            [94.2, 16.5],
            [91.0, 12.1],
            [88.8, 7.4],
            [87.9, 4.5],
        ],
    ),
    (
        GRAY,
        &[
            [90.6, -11.4],
            [97.0, -11.4],
            [96.9, -9.4],
            [98.1, -5.5],
            [99.7, -2.0],
            [101.6, 1.1],
            [103.2, 2.6],
            [101.6, 3.9],
            [100.7, 5.5],
            [100.0, 5.6],
            [97.8, 0.0],
            [93.4, -5.4],
            [91.9, -9.4],
        ],
    ),
    (
        PURPLE,
        &[
            [97.0, -11.4],
            [107.3, -11.4],
            [107.5, -7.2],
            [111.2, -5.0],
            [107.0, 5.4],
            [103.2, 2.6],
            [101.6, 1.1],
            [99.7, -2.0],
            [98.1, -5.5],
            [96.9, -9.4],
        ],
    ),
    (
        PINK,
        &[
            [106.7, 8.7],
            [111.5, 10.2],
            [115.0, 11.2],
            [117.8, 12.9],
            [121.4, 15.8],
            [125.3, 19.7],
            [128.1, 23.2],
            [129.4, 26.6],
            [119.7, 25.4],
            [119.7, 19.9],
            [112.7, 19.0],
            [111.1, 15.9],
            [108.4, 11.5],
        ],
    ),
    (
        PURPLE,
        &[
            [109.6, 6.2],
            [131.0, 15.5],
            [138.6, 18.8],
            [138.9, 22.0],
            [142.8, 25.6],
            [150.3, 29.4],
            [129.4, 26.6],
            [128.1, 23.2],
            [125.3, 19.7],
            [121.4, 15.8],
            [117.8, 12.9],
            [115.0, 11.2],
            [111.5, 10.2],
        ],
    ),
    (
        TAN,
        &[
            [138.6, 18.8],
            [145.2, 21.7],
            [153.0, 23.9],
            [161.0, 25.2],
            [161.0, 30.9],
            [150.3, 29.4],
            [142.8, 25.6],
            [138.9, 22.0],
        ],
    ),
];

/// The grate between the pavers and the concrete beside the track.
const GRATE: [[f64; 2]; 2] = [[17.0, 5.95], [119.7, 19.95]];

fn grate(a: f64) -> f64 {
    ground::along(&GRATE, a)
}

struct Layer<'a> {
    drape: &'a Drape<'a>,
    out: &'a mut MeshData,
    origin: DVec2,
}

impl Layer<'_> {
    fn shape(
        &mut self,
        m: MaterialId,
        color: Color,
        shape: &[[f64; 2]],
        lift: f32,
        on: impl Fn(&Triangle) -> bool,
    ) {
        // Courses run along the drive.
        let flat: Vec<Vec2> = shape.iter().map(|q| DVec2::from(*q).as_vec2()).collect();
        let (points, corners) = triangulate(&polygon(&flat));
        let color = color.map(|c| f32::from(c) / 255.0);
        for t in corners.as_chunks::<3>().0 {
            let c = t.map(|i| {
                let q = points[i as usize];
                let p = (world(q.as_dvec2()) - self.origin).as_vec2();
                Corner::new(p, q / REPEAT, color)
            });
            self.drape.polygon(self.out, m, &c, lift, &on);
        }
    }

    /// Stain that fades from the center to the points around.
    fn stain(
        &mut self,
        m: MaterialId,
        center: DVec2,
        ring: &[DVec2],
        color: Color,
        on: impl Fn(&Triangle) -> bool,
    ) {
        for (i, a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            self.fade(m, &[(center, 1.0), (*a, 0.0), (b, 0.0)], color, &on);
        }
    }

    /// Polygon with a share of the color's opacity at each corner.
    fn fade(
        &mut self,
        m: MaterialId,
        shape: &[(DVec2, f32)],
        color: Color,
        on: impl Fn(&Triangle) -> bool,
    ) {
        let [r, g, b, a] = color.map(|c| f32::from(c) / 255.0);
        let corners: Vec<Corner> = shape
            .iter()
            .map(|(q, k)| {
                let p = (world(*q) - self.origin).as_vec2();
                Corner::new(p, p, [r, g, b, a * k])
            })
            .collect();
        self.drape.polygon(self.out, m, &corners, LINE, on);
    }

    fn line(&mut self, m: MaterialId, color: Color, a: DVec2, b: DVec2, wide: f64, lift: f32) {
        let o = (b - a).normalize_or_zero().perp() * wide / 2.0;
        let shape = [a - o, b - o, b + o, a + o].map(|q| q.to_array());
        self.shape(m, color, &shape, lift, |_| true);
    }
}

pub(crate) fn street(t: &Triangle) -> bool {
    matches!(t.ground, Ground::Road(_) | Ground::Gutter)
}

pub(crate) fn walk(t: &Triangle) -> bool {
    !street(t)
        && !matches!(
            t.ground,
            Ground::CurbFace | Ground::CurbTop | Ground::Wall | Ground::Ballast | Ground::TrackSlab
        )
}

/// Warning strip along Track 11, wider at the doors, with tiles which faded
/// unevenly.
fn warning(l: &mut Layer, m: MaterialId, b: &SurfaceBuilder) {
    /// The block at the far end interrupts the strip.
    const BLOCK: [f64; 2] = [104.6, 114.7];
    let tile = f64::from(paving::TILE);
    let count = ((SLAB[1] - 7.9) / tile) as i32;
    let tiles = (0..count).map(|i| (7.9 + tile * f64::from(i), tile, [0.0, tile]));
    // Doors stand about as far apart as on the cars.
    let pads = (0..14).flat_map(|i| {
        let a = 15.05 + 6.6 * f64::from(i);
        [0.0, tile].map(|d| (a + d, tile, [tile, 1.12]))
    });
    let clear = |t: &(f64, f64, _)| t.0 + t.1 < BLOCK[0] || t.0 > BLOCK[1];
    for (i, (a, long, reach)) in tiles.chain(pads).filter(clear).enumerate() {
        let edge = |a: f64| Some(b.track_11(a)?.0 - EDGE - 0.01);
        let (Some(p), Some(q)) = (edge(a), edge(a + long)) else {
            continue;
        };
        let tone = 0.86 + 0.14 * crate::noise::unit(i as i64, 0, 60);
        let corner = |a: f64, v: f64, side: f64, d: f64| {
            // Shoes and cars leave the edges darker.
            let k = if d == 0.0 { tone * 0.88 } else { tone };
            let p = (world(DVec2::new(a, v - d)) - l.origin).as_vec2();
            let uv = Vec2::new(side as f32, (d / tile) as f32);
            Corner::new(p, uv, [k, k, k, 1.0])
        };
        let [near, far] = reach;
        let shape = [
            corner(a, p, 0.0, far),
            corner(a + long, q, 1.0, far),
            corner(a + long, q, 1.0, near),
            corner(a, p, 0.0, near),
        ];
        l.drape.polygon(l.out, m, &shape, LINE, walk);
    }
}

/// Paints the site over the base sheet of the tile at `origin`.
pub(crate) fn lay(
    drape: &Drape,
    out: &mut MeshData,
    b: &SurfaceBuilder,
    origin: DVec2,
    full: bool,
    m: &GroundMaterials,
) {
    if TileId::containing(ORIGIN).origin() != origin {
        return;
    }
    let mut l = Layer { drape, out, origin };
    let white = [255; 4];
    let drive = [
        [-44.0, -7.4],
        [2.6, -11.2],
        [33.0, -13.4],
        [34.4, -20.0],
        [45.6, -20.0],
        [45.6, -14.0],
        [43.0, -9.0],
        [36.0, -4.6],
        [2.6, -2.0],
        [-24.0, 0.0],
        [-44.0, 0.0],
    ];
    l.shape(m.pad, rgb(0xa9b2c0), &drive, LIFT, street);
    let all = [[-46.0, -14.0], [92.0, -22.0], [92.0, 24.0], [-46.0, 6.0]];
    l.shape(m.pad, super::CONCRETE, &all, LIFT / 2.0, walk);
    let edge = |a: f64| Some(b.track_11(a)?.0 - EDGE);
    if let (Some(p), Some(q)) = (edge(92.0), edge(SLAB[1])) {
        let platform = [
            [92.0, grate(92.0)],
            [SLAB[1], grate(SLAB[1])],
            [SLAB[1], q],
            [92.0, p],
        ];
        l.shape(m.pad, super::CONCRETE, &platform, LIFT / 2.0, walk);
    }
    let slab = [[-46.0, 0.0], [120.0, 20.0], [120.0, 32.0], [-46.0, 12.0]];
    l.shape(m.pad, super::CONCRETE, &slab, LIFT / 2.0, |t| {
        t.ground == Ground::TrackSlab
    });
    for (color, field) in FIELDS {
        l.shape(m.unit, color, field, LIFT, walk);
    }
    let [a, e] = GRATE.map(DVec2::from);
    l.line(m.stain, rgb(0x33241f), a, e, 0.3, LINE);
    let tracks: Vec<DVec2> = (0..=20)
        .filter_map(|i| {
            let a = SLAB[0] + 0.05 + (SLAB[1] - SLAB[0] - 0.1) * f64::from(i) / 20.0;
            Some(DVec2::new(a, b.track_11(a)?.0))
        })
        .collect();
    for w in tracks.windows(2) {
        for rail in [-0.753, 0.753] {
            let o = DVec2::Y * rail;
            l.line(m.sealant, white, w[0] + o, w[1] + o, 0.28, LINE - 0.001);
        }
    }
    if !full {
        return;
    }
    warning(&mut l, m.warning, b);
    let joint = |l: &mut Layer, a: [f64; 2], b: [f64; 2]| {
        l.line(m.stain, [60, 58, 56, 120], a.into(), b.into(), 0.02, LINE);
    };
    // Panels of the drive.
    for v in [0.0, -3.7] {
        joint(&mut l, [-44.0, -4.3 + v * 0.8], [2.6, -6.55 + v]);
        joint(&mut l, [2.6, -6.55 + v], [35.0, -9.2 + v]);
    }
    for i in 0..18 {
        let a = -43.0 + 4.6 * f64::from(i);
        joint(
            &mut l,
            [a, -12.8 - a.max(0.0) * 0.08],
            [a + 0.9, 1.0 - a.max(0.0) * 0.1],
        );
    }
    for w in tracks.windows(2) {
        let q = w[0];
        joint(&mut l, [q.x, q.y - 1.4], [q.x - 0.2, q.y + 1.6]);
    }
    // Panels of the walk beside Track 11.
    for w in 0..39 {
        let q = 1.5 + 3.05 * f64::from(w);
        let v = grate(q);
        let from = if q < 17.0 { v + 2.6 } else { v + 0.2 };
        joint(&mut l, [q, from], [q - 0.9, v + 7.1]);
    }
    let middle = [[1.5, 7.4], [119.7, 23.4]].map(DVec2::from);
    joint(&mut l, middle[0].into(), middle[1].into());
    // Slats across the grate.
    let n = (a.distance(e) / 0.12) as usize;
    let across = (e - a).normalize().perp() * 0.12;
    for i in 0..n {
        let q = a.lerp(e, (i as f64 + 0.5) / n as f64);
        if q.x < 40.0 {
            l.line(
                m.stain,
                rgb(0x0c0908),
                q - across,
                q + across,
                0.045,
                LINE + 0.001,
            );
        }
    }
    // Drips and tires where buses wait.
    let lane = |a: f64| b.lane_height(a).map_or(-4.0, |l| l.0);
    let path: Vec<f64> = (0..=26).map(|i| -42.0 + 3.0 * f64::from(i)).collect();
    for w in path.windows(2) {
        for (v, wide, alpha) in [(-1.0, 0.45, 60), (1.0, 0.45, 60), (0.0, 0.7, 34)] {
            let [p, q] = [w[0], w[1]].map(|a| DVec2::new(a, lane(a) + v));
            let (side, q0) = (DVec2::Y * wide, q);
            for [a, b, c, d] in [[p - side, q - side, q, p], [p, q, q + side, p + side]] {
                let k = |q: DVec2| if q == p || q == q0 { 1.0 } else { 0.0 };
                let shape = [a, b, c, d].map(|q| (q, k(q)));
                l.fade(m.stain, &shape, [24, 23, 23, alpha], street);
            }
        }
    }
    let mut spots = Vec::new();
    for i in 0..90 {
        let r = |k| f64::from(crate::noise::unit(i, k, 57));
        let a = -40.0 + 74.0 * r(1);
        let c = DVec2::new(a, lane(a) + (r(2) - 0.5) * 1.1);
        spots.push((c, 0.05 + 0.24 * r(3) * r(3), 120, true));
    }
    // Spills and worn patches on the walk.
    for i in 0..130 {
        let r = |k| f64::from(crate::noise::unit(i, k, 58));
        let a = -4.0 + 94.0 * r(1);
        let c = DVec2::new(a, grate(a) + 0.4 + 6.0 * r(2));
        spots.push((
            c,
            0.08 + 0.75 * r(3).powi(3),
            22 + (r(4) * 26.0) as u8,
            false,
        ));
    }
    for (i, (c, size, alpha, road)) in spots.into_iter().enumerate() {
        let ring: Vec<DVec2> = (0..9)
            .map(|j| {
                let turn = DVec2::from_angle(f64::from(j) / 9.0 * std::f64::consts::TAU);
                let r = crate::noise::unit(i as i64, 10 + i64::from(j), 59);
                c + turn * size * (0.7 + 0.6 * f64::from(r))
            })
            .collect();
        let on = |t: &Triangle| if road { street(t) } else { walk(t) };
        l.stain(m.stain, c, &ring, [30, 28, 27, alpha], on);
    }
}
