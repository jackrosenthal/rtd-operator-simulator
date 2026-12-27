//! Ground northwest of Chestnut Place, where the FreeRide starts.
//!
//! The coarse terrain drops into a ditch beside the light rail, slopes from the
//! plaza down to the ramp of the bus concourse, and the map knows the drive as
//! one lane.  Photos and the survey of 2020 show a level walk from the drive's
//! curb to the edge of Track 11, a track in concrete, a level plaza up to the
//! ramp's walls, and a drive which is paved up to the tower across from the
//! canopy.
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

/// Middle of the walls on both sides of the bus concourse's ramp, from the roof
/// over the ramp's mouth: beside the plaza, and across.
pub const RAMP: [&[[f64; 2]]; 2] = [
    &[
        [109.6, 6.2],
        [131.0, 15.5],
        [145.2, 21.7],
        [153.0, 23.9],
        [161.0, 25.2],
    ],
    &[[113.5, -3.1], [145.2, 10.6], [153.0, 13.5]],
];
/// From the center of Track 11 to the plaza's wall, past the platform.
pub const PARAPET: f64 = 2.45;

/// Faces of the tower across the drive.
const TOWER: [[f64; 2]; 6] = [
    [-60.0, -6.7],
    [-44.7, -7.8],
    [2.4, -11.4],
    [2.5, -11.8],
    [33.1, -14.1],
    [34.4, -16.2],
];

fn smooth(k: f64) -> f64 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

pub fn along(line: &[[f64; 2]], a: f64) -> f64 {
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

    /// Height of the plaza beside Track 11, from the survey of 2020.  The map's
    /// rails lie about a quarter of a meter lower than the survey's.
    fn plaza(&self, q: DVec2) -> Option<f64> {
        /// Where the plaza stops rising from the track.
        const LEVEL: f64 = 24.2;
        /// Above a platform's height, past the platform's end.
        const RISE: [[f64; 2]; 6] = [
            [SLAB[1], 0.0],
            [124.0, 0.07],
            [136.0, 0.07],
            [144.0, -0.06],
            [152.0, -0.24],
            [161.0, -0.4],
        ];
        let (v, rail) = self.track_11(q.x)?;
        let back = v - EDGE - q.y;
        let slope = along(&[[107.0, 0.025], [120.0, 0.012]], q.x);
        Some(
            rail + STEP
                + along(&RISE, q.x)
                + slope * back.min(LEVEL)
                + 0.01 * (back - LEVEL).max(0.0),
        )
    }

    #[allow(clippy::type_complexity)]
    fn strips(&self) -> Option<Vec<(Strip, Box<dyn Fn(DVec2, f64) -> f64 + '_>)>> {
        const WALK: [f64; 2] = [-66.0, 88.0];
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
            // The start runs into the ground beyond.
            old + (z - old) * smooth((q.x - WALK[0]) / 9.0)
        };
        // Beyond the walk, a plaza reaches to the ramp's roof and walls.
        const PLAZA: [f64; 2] = [84.0, 161.0];
        /// The plaza's side away from the track, beside a garage's ramp.
        const BACK: f64 = -10.6;
        /// Edge of the plaza below the roof over the ramp's mouth.
        const ROOF: [[f64; 2]; 2] = [[106.6, 5.6], [110.9, -4.1]];
        let plaza = |from: f64, to: f64, low: fn(f64) -> f64, reach: f64| {
            steps(from, to, 3.0)
                .map(|a| Some([a, low(a), self.track_11(a)?.0 - reach]))
                .collect::<Option<Vec<[f64; 3]>>>()
        };
        let ramp = |a: f64| match a < RAMP[0][0][0] {
            true => along(&[[ROOF[0][0], 4.9], RAMP[0][0]], a),
            false => along(RAMP[0], a),
        };
        let wide = plaza(PLAZA[0], ROOF[0][0], |_| BACK, EDGE)?;
        let narrow = plaza(ROOF[0][0], SLAB[1], ramp, EDGE)?;
        let end = plaza(SLAB[1], PLAZA[1], ramp, PARAPET)?;
        let behind = ROOF.map(|[a, v]| [a, BACK, v]).to_vec();
        let plaza_height = move |q: DVec2, old: f64| {
            let Some(z) = self.plaza(q) else { return old };
            // The garage's ramp lies higher than the plaza from here on.
            let side = smooth((q.y - BACK) / 3.0).max(smooth((q.x - 93.0) / 3.0));
            let ends = smooth((q.x - PLAZA[0]) / 3.0) * smooth((PLAZA[1] - q.x) / 7.0);
            old + (z - old) * side * ends
        };
        const ACROSS: [f64; 2] = [ROOF[1][0], 137.6];
        let across = steps(ACROSS[0], ACROSS[1], 3.0)
            .map(|a| {
                let wall = match a < RAMP[1][0][0] {
                    true => along(&[[ACROSS[0], -4.5], RAMP[1][0]], a),
                    false => along(RAMP[1], a),
                };
                [a, BACK, wall]
            })
            .collect();
        let across_height = |q: DVec2, old: f64| {
            const HEIGHT: [[f64; 2]; 4] = [
                [ACROSS[0], 1581.22],
                [120.0, 1580.92],
                [132.0, 1580.55],
                [ACROSS[1], 1580.42],
            ];
            let ends = (q.x - ACROSS[0]).min(ACROSS[1] - q.x) / 2.0;
            let k = smooth((q.y - BACK) / 3.0) * smooth(ends);
            old + (along(&HEIGHT, q.x) - old) * k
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
        let paved = |cuts, rows, faces| Strip {
            rows,
            ..strip(cuts, Ground::Sidewalk, faces)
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
            (paved(walk, 5, [false, true]), Box::new(walk_height)),
            (paved(wide, 12, [true, true]), Box::new(plaza_height)),
            (paved(behind, 6, [false; 2]), Box::new(plaza_height)),
            (
                Strip {
                    ends: true,
                    ..paved(narrow, 6, [false, true])
                },
                Box::new(plaza_height),
            ),
            (paved(end, 5, [false, true]), Box::new(plaza_height)),
            (paved(across, 5, [false; 2]), Box::new(across_height)),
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
