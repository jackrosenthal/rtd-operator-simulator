//! Compares the road or track at every stop with the ground where people
//! board, as wheels and feet meet the two in the game.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::PI;
use std::fmt::Write;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use glam::DVec2;
use rayon::prelude::*;
use rtd_core::geo::{self, TileId};
use rtd_core::network::{Mode, Network, StopIx};
use rtd_core::pack;
use rtd_core::world::{RailKind, Tile};
use rtd_world::surface::{Ground, Hit, SurfaceBuilder, TileSurface, ribbon};
use rtd_world::{ObstacleKind, Obstacles};
use tracing::info;

use crate::geom;
use crate::roads::RoadsExt;

/// Meters from the road up to the top of a normal curb.
const CURB: RangeInclusive<f64> = 0.05..=0.25;
/// Beside a road without a curb, and on a pavement which buses share with
/// people on foot.
const FLUSH: RangeInclusive<f64> = -0.2..=0.2;
/// RTD's 13-inch platforms on East Colfax.
const RAISED: RangeInclusive<f64> = 0.28..=0.38;
const LIGHT_RAIL: RangeInclusive<f64> = 0.1..=0.2;
const COMMUTER_RAIL: RangeInclusive<f64> = 1.15..=1.3;

/// Meters to the side of the driving line beyond which a stop has no bus.
const ASIDE: f64 = 9.0;

/// A vehicle's front at a stop.
struct Call {
    stop: StopIx,
    mode: Mode,
    p: DVec2,
    z: f64,
    dir: DVec2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Edge {
    Curb,
    NoCurb,
    /// Pavement all around, e.g., a parking lot.
    Lot,
    /// Floor of a station below ground, which the shared ground leaves out.
    Hall,
    BusPlatform,
    LightRail,
    CommuterRail,
    Unknown,
}

struct Found {
    edge: Edge,
    /// Meters from the road or the rails up to where people stand.
    step: f64,
    /// From the ground up to the driving line, which leaves out the crown and
    /// the bank of the road.
    drift: f64,
    /// From the stop's position in the network to the ground there.
    sign: f64,
    ground: Option<Ground>,
    missed: bool,
}

impl Found {
    const UNKNOWN: Self = Self {
        edge: Edge::Unknown,
        step: f64::NAN,
        drift: f64::NAN,
        sign: f64::NAN,
        ground: None,
        missed: false,
    };

    fn fault(&self) -> Option<&'static str> {
        let range = match self.edge {
            Edge::Curb | Edge::Hall => CURB,
            Edge::NoCurb | Edge::Lot => FLUSH,
            Edge::BusPlatform => RAISED,
            Edge::LightRail => LIGHT_RAIL,
            Edge::CommuterRail => COMMUTER_RAIL,
            Edge::Unknown => return Some("nowhere to stand"),
        };
        match self.step {
            s if self.missed && !range.contains(&s) => Some("path misses the stop"),
            s if s < *range.start() => Some("low"),
            s if s > *range.end() => Some("high"),
            _ => None,
        }
    }
}

fn calls(net: &Network) -> Vec<Call> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for pat in &net.patterns {
        let shape = &net.shapes[pat.shape.ix()];
        let flat: Vec<DVec2> = shape.path.iter().map(|&p| xy(p)).collect();
        let cum: Vec<f64> = shape.dist.iter().map(|&d| d.into()).collect();
        let z: Vec<f64> = shape.path.iter().map(|p| p[2].into()).collect();
        for s in &pat.stops {
            let (p, dir) = geom::point_at(&flat, &cum, s.dist.into());
            let cell = (p / 2.0).round().as_ivec2();
            if seen.insert((s.stop, cell)) {
                out.push(Call {
                    stop: s.stop,
                    mode: net.routes[pat.route.ix()].mode,
                    p,
                    z: geom::lerp_at(&cum, &z, s.dist.into()),
                    dir,
                });
            }
        }
    }
    out
}

/// Gates and staging spaces which no trip in the schedule serves, on the
/// nearest road.
fn idle(net: &Network, builder: &SurfaceBuilder) -> Vec<Call> {
    const REACH: f64 = 15.0;
    let served: HashSet<StopIx> = net
        .patterns
        .iter()
        .flat_map(|p| p.stops.iter().map(|s| s.stop))
        .collect();
    let roads = &builder.roads;
    net.stops
        .iter()
        .enumerate()
        .map(|(i, s)| (StopIx(i as u32), s))
        .filter(|(i, s)| !served.contains(i) && !s.is_station)
        .filter_map(|(stop, s)| {
            let (at, height) = (xy(s.pos), f64::from(s.pos[2]));
            let (_, p, z, dir) = builder
                .edges_within(at - REACH, at + REACH)
                .into_iter()
                .map(|e| &roads.edges[e.ix()])
                .filter(|e| e.class.drivable())
                .flat_map(|e| e.points.windows(2))
                .map(|w| {
                    let (a, b) = (xy(w[0]), xy(w[1]));
                    let (d, t) = geom::seg_dist(at, a, b);
                    let z = f64::from(w[0][2]) + f64::from(w[1][2] - w[0][2]) * t;
                    (d, a.lerp(b, t), z, (b - a).normalize_or_zero())
                })
                .filter(|r| r.0 < REACH && (r.2 - height).abs() < 3.0)
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            // The bus stands with its right side toward the stop.
            let dir = if geom::left(dir).dot(at - p) > 0.0 {
                -dir
            } else {
                dir
            };
            Some(Call {
                stop,
                mode: Mode::Bus,
                p,
                z,
                dir,
            })
        })
        .collect()
}

fn xy(p: [f32; 3]) -> DVec2 {
    DVec2::new(p[0].into(), p[1].into())
}

/// Tiles around one group of stops, laid out on demand.
struct Near<'a> {
    data: &'a Path,
    builder: &'a SurfaceBuilder,
    tiles: HashMap<TileId, Option<TileSurface>>,
}

impl Near<'_> {
    fn tile(&mut self, p: DVec2) -> Option<&TileSurface> {
        let id = TileId::containing(p);
        self.tiles
            .entry(id)
            .or_insert_with(|| {
                let t: Tile = pack::load(&pack::tile_path(self.data, id)).ok()?;
                Some(self.builder.build(&t))
            })
            .as_ref()
    }

    fn ground(&mut self, p: DVec2, near: f64, reach: f64) -> Option<Hit> {
        self.tile(p)?.at(p, near, reach)
    }
}

fn paved(g: Ground) -> bool {
    matches!(g, Ground::Road(_) | Ground::Gutter | Ground::TrackSlab)
}

fn bus(near: &mut Near, c: &Call, stop: [f32; 3]) -> Found {
    let mut found = Found::UNKNOWN;
    let sign = near.ground(xy(stop), stop[2].into(), 3.0);
    if let Some(h) = sign {
        found.sign = f64::from(stop[2]) - h.z;
    }
    let Some(middle) = near.ground(c.p, c.z, 3.0) else {
        return found;
    };
    // People wait at the stop's position where pavement reaches far to the
    // side, as in a lot, or where a hall brings its floor, as at Union Station.
    found.step = sign.map_or(stop[2].into(), |h| h.z) - middle.z;
    found.ground = sign.map(|h| h.ground);
    found.edge = match sign {
        Some(h) if paved(h.ground) => Edge::Lot,
        Some(_) => Edge::NoCurb,
        None => Edge::Hall,
    };
    found.drift = c.z - middle.z;
    let out = -geom::left(c.dir);
    // Beside the front door, from the side of the bus to the far side of a
    // parking lane.
    let door = c.p - c.dir;
    found.missed = (xy(stop) - door).dot(out).abs() > ASIDE;
    let platform = RAISED.contains(&(f64::from(stop[2]) - c.z))
        && near
            .builder
            .edges_within(c.p - 2.0, c.p + 2.0)
            .iter()
            .any(|e| ribbon::platform(&near.builder.roads.edges[e.ix()]).is_some());
    let mut road = middle.z;
    for i in 0..140 {
        let d = 1.3 + 0.05 * f64::from(i);
        let Some(h) = near.ground(door + out * d, road, 3.0) else {
            return found;
        };
        if paved(h.ground) {
            road = h.z;
            continue;
        }
        let Some(stand) = near.ground(door + out * (d + 0.8), h.z.max(road), 3.0) else {
            return found;
        };
        let curb = matches!(
            h.ground,
            Ground::CurbFace | Ground::CurbTop | Ground::Wall | Ground::CurbRamp | Ground::Tactile
        );
        found.edge = match (platform, curb) {
            (true, _) => Edge::BusPlatform,
            (_, true) => Edge::Curb,
            _ => Edge::NoCurb,
        };
        // Past the edge of a bridge, the ground lies far below.
        let stand = if stand.z < road - 2.5 { h } else { stand };
        found.step = stand.z - road;
        found.ground = Some(stand.ground);
        return found;
    }
    found
}

/// Beside the front of a train, or at the end of a platform which the train
/// passes.  The platform may lie across the edge of a tile.
fn train(near: &mut Near, c: &Call, stop: [f32; 3]) -> Found {
    const ASIDE: f64 = 60.0;
    let builder = near.builder;
    let rail = |p: DVec2| {
        builder
            .rails_within(p - 8.0, p + 8.0)
            .into_iter()
            .map(|e| &builder.rails.edges[e.ix()])
            .filter(|e| e.kind != RailKind::Freight)
            .flat_map(|e| e.points.windows(2))
            .map(|w| {
                let (d, t) = geom::seg_dist(p, xy(w[0]), xy(w[1]));
                (d, f64::from(w[0][2]) + f64::from(w[1][2] - w[0][2]) * t)
            })
            .filter(|r| (r.1 - c.z).abs() < 4.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|r| r.1)
    };
    let at = xy(stop);
    let mut best: Option<(f64, f64, f64)> = None;
    for corner in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let Some(s) = near.tile(at + DVec2::from(corner) * ASIDE) else {
            continue;
        };
        for deck in &s.decks {
            let r = &deck.outline;
            let p = |i: usize| r[i % r.len()].as_dvec2();
            let (gap, q) = (0..r.len())
                .map(|i| {
                    let (d, t) = geom::seg_dist(at, p(i), p(i + 1));
                    (d, p(i).lerp(p(i + 1), t))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            let d = if deck.holds(at) { 0.0 } else { gap };
            let (q, z) = match d < 12.0 {
                true => (c.p, Some(c.z)),
                false => (q, rail(q)),
            };
            if let Some(z) = z
                && d < ASIDE
                && (deck.height(q) - z).abs() < 4.0
                && best.is_none_or(|b| d < b.0)
            {
                best = Some((d, deck.height(q), z));
            }
        }
    }
    let Some((_, top, z)) = best else {
        return Found::UNKNOWN;
    };
    Found {
        edge: match c.mode {
            Mode::LightRail => Edge::LightRail,
            _ => Edge::CommuterRail,
        },
        step: top - z,
        drift: 0.0,
        sign: 0.0,
        ground: Some(Ground::Platform),
        missed: false,
    }
}

/// Writes `cache/boarding-report.tsv`, worst first, and logs a summary.
pub fn check(data: &Path) -> Result<()> {
    let net: Network = pack::load(&data.join("pack/network.bin"))?;
    let builder = SurfaceBuilder::new(
        Arc::new(pack::load(&data.join("pack/roads.bin"))?),
        Arc::new(pack::load(&data.join("pack/rails.bin"))?),
    )
    .with_stored(data);
    let mut groups: BTreeMap<(i32, i32), Vec<Call>> = BTreeMap::new();
    for c in calls(&net).into_iter().chain(idle(&net, &builder)) {
        let id = TileId::containing(c.p);
        groups.entry((id.x, id.y)).or_default().push(c);
    }
    let found: Vec<(Call, Found)> = groups
        .into_values()
        .collect::<Vec<_>>()
        .into_par_iter()
        .flat_map_iter(|group| {
            let mut near = Near {
                data,
                builder: &builder,
                tiles: HashMap::new(),
            };
            group
                .into_iter()
                .filter_map(|c| {
                    near.tile(c.p)?;
                    let stop = net.stops[c.stop.ix()].pos;
                    let f = match c.mode {
                        Mode::Bus => bus(&mut near, &c, stop),
                        _ => train(&mut near, &c, stop),
                    };
                    Some((c, f))
                })
                .collect::<Vec<_>>()
        })
        .collect();

    let mut count: BTreeMap<Edge, (u32, u32)> = BTreeMap::new();
    for (_, f) in &found {
        let n = count.entry(f.edge).or_default();
        n.0 += 1;
        n.1 += u32::from(f.fault().is_some());
    }
    for (edge, (all, bad)) in &count {
        info!("{edge:?}: {all} places where vehicles stop, {bad} with a wrong step");
    }
    let mut bad: Vec<_> = found
        .iter()
        .filter_map(|(c, f)| Some((c, f, f.fault()?)))
        .collect();
    let off = |f: &Found| {
        if f.step.is_nan() {
            99.0
        } else {
            f.step.abs().max(f.drift.abs())
        }
    };
    bad.sort_by(|a, b| off(b.1).total_cmp(&off(a.1)));
    let mut text =
        String::from("stop\tname\tlat\tlon\tedge\tfault\tstep_m\tdrift_m\tsign_m\tground\n");
    for (c, f, fault) in bad {
        let s = &net.stops[c.stop.ix()];
        let (lat, lon) = geo::unproject(c.p);
        writeln!(
            text,
            "{}\t{}\t{lat:.6}\t{lon:.6}\t{:?}\t{fault}\t{:.2}\t{:.2}\t{:.2}\t{}",
            s.id,
            s.name,
            f.edge,
            f.step,
            f.drift,
            f.sign,
            f.ground.map_or(String::new(), |g| format!("{g:?}"))
        )?;
    }
    pack::replace(&data.join("cache/boarding-report.tsv"), text.as_bytes())?;
    Ok(())
}

/// Lists trees and poles in the way of a bus that pulls up to a stop, nearest to
/// the pavement first.
pub fn curbside(data: &Path) -> Result<()> {
    const APART: f64 = 0.45;
    const STEP: f64 = 0.05;
    let net: Network = pack::load(&data.join("pack/network.bin"))?;
    let builder = SurfaceBuilder::new(
        Arc::new(pack::load(&data.join("pack/roads.bin"))?),
        Arc::new(pack::load(&data.join("pack/rails.bin"))?),
    )
    .with_stored(data);
    let mut groups: BTreeMap<(i32, i32), Vec<Call>> = BTreeMap::new();
    for c in calls(&net).into_iter().filter(|c| c.mode == Mode::Bus) {
        let id = TileId::containing(c.p);
        groups.entry((id.x, id.y)).or_default().push(c);
    }
    let groups: Vec<_> = groups.into_values().collect();
    let found: Vec<(f64, DVec2, ObstacleKind, StopIx)> = groups
        .into_par_iter()
        .flat_map_iter(|group| {
            let mut near = Near {
                data,
                builder: &builder,
                tiles: HashMap::new(),
            };
            let mut solids: HashMap<TileId, Option<Obstacles>> = HashMap::new();
            let mut out: BTreeMap<[i64; 2], (f64, DVec2, ObstacleKind, StopIx)> = BTreeMap::new();
            for c in group {
                let mut posts = Vec::new();
                let middle = c.p - c.dir * 8.0;
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                let ids: HashSet<TileId> = corners
                    .iter()
                    .map(|&q| TileId::containing(middle + DVec2::from(q) * 22.0))
                    .collect();
                for id in ids {
                    let solid = solids.entry(id).or_insert_with(|| {
                        let t: Tile = pack::load(&pack::tile_path(data, id)).ok()?;
                        Some(Obstacles::new(&t, vec![]))
                    });
                    if let Some(solid) = solid {
                        solid.near(middle, 22.0, &mut |o| posts.push(*o));
                    }
                }
                posts.retain(|o| {
                    let off = o.a - c.p;
                    matches!(o.kind, ObstacleKind::Tree | ObstacleKind::Pole)
                        && (-20.0..6.0).contains(&off.dot(c.dir))
                        && (0.0..7.0).contains(&-off.dot(geom::left(c.dir)))
                });
                for o in posts {
                    let mut paved = |d: f64| {
                        (0..16).any(|i| {
                            let p = o.a + DVec2::from_angle(f64::from(i) * PI / 8.0) * d;
                            near.ground(p, c.z, 3.0).is_some_and(|h| paved(h.ground))
                        })
                    };
                    let steps = ((o.radius + APART) / STEP).ceil() as u32;
                    let gap = (0..steps).map(|i| f64::from(i) * STEP).find(|&d| paved(d));
                    if let Some(gap) = gap {
                        let key = [(o.a.x * 10.0) as i64, (o.a.y * 10.0) as i64];
                        out.insert(key, (gap - o.radius, o.a, o.kind, c.stop));
                    }
                }
            }
            out.into_values()
        })
        .collect();
    let mut found = found;
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!(
        "{} trees and poles within {APART} m of the pavement",
        found.len()
    );
    for (gap, p, kind, stop) in found {
        let (lat, lon) = geo::unproject(p);
        println!(
            "{gap:.2} m  {kind:?}  {lat:.6},{lon:.6}  {}",
            net.stops[stop.ix()].name
        );
    }
    Ok(())
}
