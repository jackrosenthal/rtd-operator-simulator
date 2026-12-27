//! Ground northwest of Chestnut Place, where the FreeRide starts.
//!
//! The survey's terrain drops into a ditch beside the light rail, and the map
//! knows the drive as one lane.  Photos show a level walk from the drive's
//! curb to the edge of Track 11, a track in concrete, and a drive which is
//! paved up to the tower across from the canopy.
//!
//! Places are in meters along `a`, northeast beside the drive, and `v`, away
//! from the drive toward the tracks.

use glam::DVec2;
use rtd_core::geo::TileId;
use rtd_core::world::{RailKind, RoadClass, Surface};

use super::lay::{Strip, lay};
use super::{Ground, Level, SurfaceBuilder, TileSurface};

pub const ORIGIN: DVec2 = DVec2::new(-281.0, 239.0);
/// Direction of `a`, 50 degrees from east.
pub const ALONG: DVec2 = DVec2::new(0.642_787_609_7, 0.766_044_443_1);

/// Where concrete surrounds the rails of Track 11.
pub const SLAB: [f64; 2] = [-3.6, 119.7];
/// The platform beside the slab goes on past the walk, this wide, and begins
/// before the walk's end sinks.
pub const PLATFORM: [f64; 2] = [84.0, SLAB[1]];
pub const PLATFORM_WIDTH: f64 = 6.4;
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
    pub(super) fn lay_walk(&self, mut s: TileSurface) -> TileSurface {
        if TileId::containing(ORIGIN) != s.id {
            return s;
        }
        let Some(plan) = self.strips() else { return s };
        let origin = s.id.origin();
        for sheets in [&mut s.sheets, &mut s.coarse] {
            if let Some(sheet) = sheets.iter_mut().find(|s| s.level == Level::Base) {
                for (strip, height) in &plan {
                    lay(sheet, &|q| world(q) - origin, strip, height);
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
        // The plaza lies lower than the platform's far end.
        const DROP: f64 = 104.0;
        const BLEND: f64 = 4.0;
        let platform = |from: f64, to: f64, wide: f64| -> Option<Vec<[f64; 3]>> {
            steps(from, to, 3.0)
                .map(|a| {
                    let v = self.track_11(a)?.0 - EDGE;
                    Some([a, v - wide, v])
                })
                .collect()
        };
        let near = platform(PLATFORM[0], DROP, PLATFORM_WIDTH + BLEND)?;
        let end = platform(DROP, PLATFORM[1], PLATFORM_WIDTH)?;
        let platform_height = move |q: DVec2, old: f64| {
            let Some((v, rail)) = self.track_11(q.x) else {
                return old;
            };
            let back = v - EDGE - q.y;
            // Water runs to the track.
            let z = rail + STEP + 0.022 * back;
            let smooth = |k: f64| {
                let k = k.clamp(0.0, 1.0);
                k * k * (3.0 - 2.0 * k)
            };
            let k =
                smooth((PLATFORM_WIDTH + BLEND - back) / BLEND) * smooth((q.x - PLATFORM[0]) / 3.0);
            old + (z - old) * k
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
                    cuts: near,
                    rows: 8,
                    ground: Ground::Sidewalk,
                    faces: [false, true],
                    ends: true,
                },
                Box::new(platform_height),
            ),
            (
                Strip {
                    cuts: end,
                    rows: 4,
                    ground: Ground::Sidewalk,
                    faces: [true, true],
                    ends: true,
                },
                Box::new(platform_height),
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
