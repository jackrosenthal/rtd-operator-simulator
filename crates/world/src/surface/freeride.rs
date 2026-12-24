//! Ground northwest of Chestnut Place, where the FreeRide starts.
//!
//! The survey's terrain drops into a ditch beside the light rail, and the map
//! knows the drive as one lane.  Photos show a level walk from the drive's
//! curb to the edge of Track 11, a track in concrete, and a drive which is
//! paved up to the tower across from the canopy.
//!
//! Places are in meters along `a`, northeast beside the drive, and `v`, away
//! from the drive toward the tracks.

use std::collections::HashMap;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{RailKind, RoadClass, Surface};

use super::{Ground, Level, Sheet, SurfaceBuilder, TileSurface, Triangle};

pub const ORIGIN: DVec2 = DVec2::new(-281.0, 239.0);
/// Direction of `a`, 50 degrees from east.
pub const ALONG: DVec2 = DVec2::new(0.642_787_609_7, 0.766_044_443_1);

/// Where concrete surrounds the rails of Track 11.
pub const SLAB: [f64; 2] = [-3.6, 117.0];
/// From the center of a track to the edge of the walk beside the track.
pub const EDGE: f64 = 1.45;
/// Curb of the platform above the rails.
const STEP: f64 = super::platform::LIGHT_RAIL;

pub fn world(q: DVec2) -> DVec2 {
    ORIGIN + ALONG * q.x + ALONG.perp() * q.y
}

pub fn place(p: DVec2) -> DVec2 {
    let d = p - ORIGIN;
    DVec2::new(d.dot(ALONG), d.dot(ALONG.perp()))
}

/// The low wall between the walk and the ballast, from the bridge to the slab.
pub const WALL: [[f64; 2]; 5] = [
    [-66.0, 0.9],
    [-56.0, 3.1],
    [-45.0, 4.3],
    [-14.0, 7.5],
    [-2.6, 9.6],
];

/// Faces of the tower across the drive.
const TOWER: [[f64; 2]; 6] = [
    [-60.0, -6.7],
    [-44.7, -7.8],
    [2.4, -11.4],
    [2.5, -11.8],
    [33.1, -14.1],
    [34.4, -16.2],
];

fn along(line: &[[f64; 2]], a: f64) -> f64 {
    let i = line.partition_point(|p| p[0] <= a).clamp(1, line.len() - 1);
    let (p, q) = (line[i - 1], line[i]);
    let t = ((a - p[0]) / (q[0] - p[0])).clamp(0.0, 1.0);
    p[1] + (q[1] - p[1]) * t
}

/// Ground between two lines, as places along `a` with the range of `v`.
struct Strip {
    cuts: Vec<[f64; 3]>,
    /// Rows of triangles from side to side.
    rows: usize,
    ground: Ground,
    /// Whether the sides with less and more `v` show a face down to, or up
    /// to, what lies beside them.
    faces: [bool; 2],
    /// Whether the first and the last cut do, too.  Otherwise, they follow the
    /// ground which they meet.
    ends: bool,
}

impl SurfaceBuilder {
    /// Where the lines cross `a`: `v`, height, and slope, by rising `v`.
    fn crossings<'a>(lines: impl Iterator<Item = &'a [[f32; 3]]>, a: f64) -> Vec<(f64, f64, f64)> {
        let mut out = Vec::new();
        for w in lines.flat_map(|l| l.windows(2)) {
            let [p, q] = [w[0], w[1]].map(|p| place(DVec2::new(p[0].into(), p[1].into())));
            let (p, q, z) = if p.x < q.x {
                (p, q, [w[0][2], w[1][2]])
            } else {
                (q, p, [w[1][2], w[0][2]])
            };
            if (p.x..q.x).contains(&a) {
                let t = (a - p.x) / (q.x - p.x);
                let z = z.map(f64::from);
                let slope = (q.y - p.y) / (q.x - p.x);
                out.push((p.y + (q.y - p.y) * t, z[0] + (z[1] - z[0]) * t, slope));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// Center of Track 11 beside the canopy: `v` and the height of the rails.
    pub fn track_11(&self, a: f64) -> Option<(f64, f64)> {
        let c = world(DVec2::new(a, 14.0));
        let rails = self.rails_within(c - 24.0, c + 24.0);
        let lines = rails
            .iter()
            .map(|e| &self.rails.edges[e.ix()])
            .filter(|e| e.kind == RailKind::LightRail)
            .map(|e| &e.points[..]);
        let first = Self::crossings(lines, a).into_iter().next()?;
        Some((first.0, first.1))
    }

    /// Middle of the FreeRide's lane: `v`, height, and slope.
    fn lane(&self, a: f64) -> Option<(f64, f64, f64)> {
        let c = world(DVec2::new(a, -6.0));
        let edges = self.edges_within(c - 24.0, c + 24.0);
        let lines = edges
            .iter()
            .map(|e| &self.roads.edges[e.ix()])
            .filter(|e| e.class == RoadClass::Busway && !e.tunnel)
            .map(|e| &e.points[..]);
        Self::crossings(lines, a)
            .into_iter()
            .rfind(|c| c.1 > 1579.0)
    }

    /// Middle of the FreeRide's lane at `a`: `v`, and the height.
    pub fn lane_height(&self, a: f64) -> Option<(f64, f64)> {
        self.lane(a).map(|l| (l.0, l.1))
    }

    /// Lays the walk, the slab, and the drive over the tile's own ground.
    pub(super) fn regrade(&self, mut s: TileSurface) -> TileSurface {
        if TileId::containing(ORIGIN) != s.id {
            return s;
        }
        let Some(plan) = self.strips() else { return s };
        let origin = s.id.origin();
        for sheets in [&mut s.sheets, &mut s.coarse] {
            if let Some(sheet) = sheets.iter_mut().find(|s| s.level == Level::Base) {
                for (strip, height) in &plan {
                    lay(sheet, origin, strip, height);
                }
            }
        }
        TileSurface::new(s.id, s.sheets, s.coarse)
    }

    #[allow(clippy::type_complexity)]
    fn strips(&self) -> Option<Vec<(Strip, Box<dyn Fn(DVec2, f64) -> f64 + '_>)>> {
        const WALK: [f64; 2] = [-66.0, 97.0];
        /// Southwest of here, the drive turns under the tower.
        const TURN: f64 = -44.0;
        let steps = |from: f64, to: f64, pitch: f64| {
            let n = ((to - from) / pitch).ceil() as usize;
            (0..=n).map(move |i| from + (to - from) * i as f64 / n as f64)
        };
        // Behind the curb, which the map's own ground has.
        let curb = |a: f64| match self.lane(a.min(35.0)) {
            Some(l) if a < TURN => l.0 + 2.45 * (1.0 + l.2 * l.2).sqrt(),
            Some(l) if a <= 35.0 => l.0 + 2.45,
            Some(l) => (l.0 + 2.45) + (a - 35.0).min(10.0) * 0.45,
            None => -2.0,
        };
        let far = |a: f64| {
            if a < SLAB[0] {
                Some(along(&WALL, a))
            } else {
                self.track_11(a).map(|t| t.0 - EDGE)
            }
        };
        let walk: Vec<[f64; 3]> = steps(WALK[0], TURN, 1.0)
            .chain(steps(TURN, SLAB[0], 3.4))
            .chain(steps(SLAB[0] + 1e-3, WALK[1], 3.4))
            .map(|a| Some([a, curb(a), far(a)?]))
            .collect::<Option<_>>()?;
        let slab: Vec<[f64; 3]> = steps(SLAB[0], SLAB[1], 6.0)
            .map(|a| {
                let v = self.track_11(a)?.0;
                Some([a, v - EDGE, v + 1.95])
            })
            .collect::<Option<_>>()?;
        let drive: Vec<[f64; 3]> = steps(TURN, 34.0, 4.0)
            .chain([36.0, 38.0, 40.0, 41.4])
            .map(|a| {
                let l = self.lane(a)?;
                let v = l.0 - 1.72 * (1.0 + l.2 * l.2).sqrt();
                let tower = if a > 34.4 { -21.0 } else { along(&TOWER, a) };
                Some([a, tower + 0.95, v])
            })
            .collect::<Option<_>>()?;
        // The map's pavement cuts into the walk here, where aerial photos show
        // one curb along the drive.
        let beside = |from: f64, to: f64| -> Option<Vec<[f64; 3]>> {
            steps(30.4, 36.6, 0.8)
                .map(|a| {
                    let l = self.lane(a)?;
                    let v = l.0 + 1.82 * (1.0 + l.2 * l.2).sqrt();
                    Some([a, v + from, (v + to).min(curb(a) + 0.5)])
                })
                .collect()
        };
        let (pan, stone, back) = (beside(-0.45, 0.0)?, beside(0.0, 0.18)?, beside(0.16, 9.0)?);
        let edges = walk.clone();
        let walk_height = move |q: DVec2, old: f64| {
            let range = |k: usize| {
                let line: Vec<[f64; 2]> = edges.iter().map(|c| [c[0], c[k]]).collect();
                along(&line, q.x)
            };
            let (lo, hi) = (range(1), range(2));
            let rail = self.track_11(q.x.max(SLAB[0])).map_or(1580.45, |t| t.1);
            let curb = self.lane(q.x.min(35.0)).map_or(1581.2, |l| l.1) + 0.13;
            let t = ((q.y - lo) / (hi - lo)).clamp(0.0, 1.0);
            let z = curb + (rail + STEP - curb) * t;
            // The ends run into the ground beyond.
            let end = (q.x - WALK[0]).min(WALK[1] - q.x) / 9.0;
            let k = end.clamp(0.0, 1.0);
            old + (z - old) * k * k * (3.0 - 2.0 * k)
        };
        let slab_height = |q: DVec2, old: f64| self.track_11(q.x).map_or(old, |t| t.1);
        let drive_height = |q: DVec2, old: f64| {
            let Some(l) = self.lane(q.x) else { return old };
            // Water runs to the curb of the canopy.
            l.1 - 0.03 + (l.0 - q.y - 1.8) * 0.012
        };
        let above =
            |rise: f64| move |q: DVec2, old: f64| self.lane(q.x).map_or(old, |l| l.1 + rise);
        let strip = |cuts, ground, faces| Strip {
            cuts,
            rows: 1,
            ground,
            faces,
            ends: false,
        };
        Some(vec![
            (
                strip(pan, Ground::Gutter, [false; 2]),
                Box::new(above(-0.025)),
            ),
            (
                strip(back, Ground::Sidewalk, [false; 2]),
                Box::new(above(0.13)),
            ),
            (
                strip(stone, Ground::CurbTop, [true, false]),
                Box::new(above(0.13)),
            ),
            (
                Strip {
                    cuts: walk,
                    rows: 5,
                    ground: Ground::Sidewalk,
                    faces: [false, true],
                    ends: false,
                },
                Box::new(walk_height),
            ),
            (
                Strip {
                    cuts: slab,
                    rows: 1,
                    ground: Ground::TrackSlab,
                    faces: [false, true],
                    ends: true,
                },
                Box::new(slab_height),
            ),
            (
                Strip {
                    cuts: drive,
                    rows: 2,
                    ground: Ground::Road(Surface::Concrete),
                    faces: [true, false],
                    ends: true,
                },
                Box::new(drive_height),
            ),
        ])
    }
}

/// Height of the sheet at `p` among `near`, or of the closest corner.
fn height(sheet: &Sheet, near: &[usize], p: Vec2) -> f32 {
    let mut closest = (f32::MAX, 0.0);
    for &i in near {
        let [a, b, c] = sheet.triangles[i].v.map(|i| sheet.positions[i as usize]);
        let (e1, e2, q) = ((b - a).truncate(), (c - a).truncate(), p - a.truncate());
        let det = e1.perp_dot(e2);
        if det > 1e-9 {
            let (u, v) = (q.perp_dot(e2) / det, e1.perp_dot(q) / det);
            if u >= -1e-3 && v >= -1e-3 && u + v <= 1.002 {
                return a.z + (b.z - a.z) * u + (c.z - a.z) * v;
            }
        }
        for v in [a, b, c] {
            let d = v.truncate().distance_squared(p);
            if d < closest.0 {
                closest = (d, v.z);
            }
        }
    }
    closest.1
}

/// Splits a convex shape along the line from `a` to `b`: left, and right.
fn split(shape: &[Vec3], a: Vec2, b: Vec2) -> [Vec<Vec3>; 2] {
    let d = (b - a).normalize_or_zero();
    let side = |p: Vec3| {
        let s = d.perp_dot(p.truncate() - a);
        if s.abs() < 1e-4 { 0.0 } else { s }
    };
    let mut out = [Vec::new(), Vec::new()];
    for (i, &p) in shape.iter().enumerate() {
        let q = shape[(i + 1) % shape.len()];
        let (s, t) = (side(p), side(q));
        if s >= 0.0 {
            out[0].push(p);
        }
        if s <= 0.0 {
            out[1].push(p);
        }
        if s * t < 0.0 {
            let m = p.lerp(q, s / (s - t));
            out[0].push(m);
            out[1].push(m);
        }
    }
    out.map(|v| if v.len() < 3 { Vec::new() } else { v })
}

/// Collects corners, and shares those at one place.
struct Corners<'a> {
    positions: &'a mut Vec<Vec3>,
    known: HashMap<[i32; 3], u32>,
}

impl Corners<'_> {
    fn at(&mut self, p: Vec3) -> u32 {
        let key = (p * 1000.0).round().as_ivec3().to_array();
        *self.known.entry(key).or_insert_with(|| {
            self.positions.push(p);
            self.positions.len() as u32 - 1
        })
    }
}

/// Puts a strip in place of the sheet's ground.
fn lay(sheet: &mut Sheet, origin: DVec2, strip: &Strip, z: &dyn Fn(DVec2, f64) -> f64) {
    let at = |a: f64, v: f64| (world(DVec2::new(a, v)) - origin).as_vec2();
    let quads: Vec<[Vec2; 4]> = strip
        .cuts
        .windows(2)
        .filter(|w| w[1][0] - w[0][0] > 0.01)
        .map(|w| {
            let ([a, lo, hi], [b, lo1, hi1]) = (w[0], w[1]);
            [at(a, lo), at(b, lo1), at(b, hi1), at(a, hi)]
        })
        .collect();
    let bounds = |p: &[Vec2]| {
        p.iter().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |b, q| {
            (b.0.min(*q), b.1.max(*q))
        })
    };
    let boxes: Vec<_> = quads.iter().map(|q| bounds(q)).collect();
    let (lo, hi) = bounds(&quads.concat());
    let corners = |t: &Triangle| t.v.map(|i| sheet.positions[i as usize]);
    let near: Vec<usize> = (0..sheet.triangles.len())
        .filter(|&i| {
            let (a, b) = bounds(&corners(&sheet.triangles[i]).map(Vec3::truncate));
            a.cmplt(hi + 1.0).all() && b.cmpgt(lo - 1.0).all()
        })
        .collect();
    let old = |q: DVec2| height(sheet, &near, at(q.x, q.y));
    let new = |q: DVec2| z(q, old(q).into()) as f32;

    let mut shapes: Vec<(Vec<Vec3>, Ground, Option<_>)> = Vec::new();
    let mut gone = vec![false; sheet.triangles.len()];
    for &i in &near {
        let t = &sheet.triangles[i];
        let shape = corners(t).to_vec();
        let mut pieces = vec![shape];
        let mut cut = false;
        for (q, b) in quads.iter().zip(&boxes) {
            let mut kept = Vec::new();
            for mut inside in pieces {
                let flat: Vec<Vec2> = inside.iter().map(|p| p.truncate()).collect();
                let (lo, hi) = bounds(&flat);
                if lo.cmpge(b.1).any() || hi.cmple(b.0).any() {
                    kept.push(inside);
                    continue;
                }
                let whole = inside.clone();
                let mut outside = Vec::new();
                for k in 0..4 {
                    let [l, r] = split(&inside, q[k], q[(k + 1) % 4]);
                    outside.push(r);
                    inside = l;
                    if inside.is_empty() {
                        break;
                    }
                }
                if inside.is_empty() {
                    kept.push(whole);
                } else {
                    cut = true;
                    kept.extend(outside.into_iter().filter(|p| !p.is_empty()));
                }
            }
            pieces = kept;
        }
        if cut {
            gone[i] = true;
            shapes.extend(pieces.into_iter().map(|p| (p, t.ground, t.edge)));
        }
    }

    let rows = strip.rows;
    let grid: Vec<Vec<(DVec2, f32)>> = strip
        .cuts
        .iter()
        .map(|&[a, lo, hi]| {
            (0..=rows)
                .map(|k| DVec2::new(a, lo + (hi - lo) * k as f64 / rows as f64))
                .map(|q| (q, new(q)))
                .collect()
        })
        .collect();
    let corner = |(q, z): (DVec2, f32)| at(q.x, q.y).extend(z);
    let mut faces: Vec<[Vec3; 4]> = Vec::new();
    // Upright face along an edge with the strip to the left.
    let mut face = |p: (DVec2, f32), q: (DVec2, f32), out: DVec2| {
        let below = |c: (DVec2, f32)| corner((c.0, old(c.0 + out * 0.03)));
        let (a, b, c, d) = (corner(p), corner(q), below(p), below(q));
        if (a.z - c.z).max(b.z - d.z) > 0.01 {
            faces.push([c, d, b, a]);
        } else if (a.z - c.z).min(b.z - d.z) < -0.01 {
            faces.push([b, a, c, d]);
        }
    };
    // Corners between `p` and `q`, close enough to follow uneven ground.
    let follow = |p: (DVec2, f32), q: (DVec2, f32)| {
        let n = (p.0.distance(q.0) / 0.2).ceil() as usize;
        (1..n).map(move |i| p.0.lerp(q.0, i as f64 / n as f64))
    };
    for (i, w) in grid.windows(2).enumerate() {
        for k in 0..rows {
            let [a, b, c, d] = [w[0][k], w[1][k], w[1][k + 1], w[0][k + 1]];
            let mut q = [b, c, d].map(corner).to_vec();
            if i == 0 && !strip.ends {
                q.extend(follow(d, a).map(|q| corner((q, new(q)))));
            }
            q.push(corner(a));
            if i + 2 == grid.len() && !strip.ends {
                // Turned so that the first corner is off the last cut.
                q = vec![corner(d), corner(a), corner(b)];
                q.extend(follow(b, c).map(|q| corner((q, new(q)))));
                q.push(corner(c));
            }
            shapes.push((q, strip.ground, None));
        }
        if strip.faces[0] {
            face(w[0][0], w[1][0], DVec2::NEG_Y);
        }
        if strip.faces[1] {
            face(w[1][rows], w[0][rows], DVec2::Y);
        }
    }
    let (first, last) = (&grid[0], &grid[grid.len() - 1]);
    for k in (0..rows).filter(|_| strip.ends) {
        face(first[k + 1], first[k], DVec2::NEG_X);
        face(last[k], last[k + 1], DVec2::X);
    }

    let mut i = 0;
    sheet.triangles.retain(|_| {
        i += 1;
        !gone[i - 1]
    });
    let mut known = Corners {
        positions: &mut sheet.positions,
        known: HashMap::new(),
    };
    for (shape, ground, edge) in shapes {
        let v: Vec<u32> = shape.iter().map(|&p| known.at(p)).collect();
        for k in 2..v.len() {
            let v = [v[0], v[k - 1], v[k]];
            if v[0] != v[1] && v[1] != v[2] && v[0] != v[2] {
                sheet.triangles.push(Triangle { v, ground, edge });
            }
        }
    }
    known.known.clear();
    for f in faces {
        let v = f.map(|p| known.at(p));
        for v in [[v[0], v[1], v[2]], [v[0], v[2], v[3]]] {
            if v[0] != v[1] && v[1] != v[2] && v[0] != v[2] {
                sheet.triangles.push(Triangle {
                    v,
                    ground: Ground::CurbFace,
                    edge: None,
                });
            }
        }
    }
}
