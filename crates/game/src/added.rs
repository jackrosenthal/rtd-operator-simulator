//! Trips which RTD's timetable feed leaves out: the ways between stops along
//! the streets, and the days of the timetable.

use std::hash::{Hash, Hasher};
use std::path::Path;

use anyhow::{Context, Result};
use glam::{DVec2, DVec3, Vec3};
use jiff::Span;
use jiff::civil::Date;
use rtd_core::network::*;
use rtd_core::{files, pack};
use rtd_schedule::calendar;
use rtd_world::surface::ribbon::Drift;
use rtd_world::{Driver, RoadPath, StreamConfig, World};
use rustc_hash::FxHasher;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Bump when the same places and roads give other ways.
const VERSION: u32 = 17;
/// Meters between the lane's center and a stop: the least leaves the bus clear
/// of whoever waits, and the most is how far a bus pulls over.
const ASIDE: (f64, f64) = (1.95, 4.5);
/// Meters of line before the first stop.
const RUN_IN: f32 = 20.0;

/// The line of a trip.
#[derive(Clone, Serialize, Deserialize)]
pub struct Way {
    pub path: Vec<[f32; 3]>,
    pub dist: Vec<f32>,
    pub legs: Vec<PathLeg>,
    /// Of each stop, along the path.
    pub along: Vec<f32>,
    /// Beside the curb.
    pub stops: Vec<[f32; 3]>,
}

/// A place on the way, and the heading of the bus there, when known.
pub type Point = (DVec3, Option<f64>);

impl Way {
    /// Computes the way through `points`, and calls at those of `calling`.
    pub fn along(world: &World, points: &[Point], calling: &[usize]) -> Option<Self> {
        let (path, passed) = world.path_past(points, Driver::Bus)?;
        let along: Vec<f64> = calling.iter().map(|&i| passed[i]).collect();
        let mut way = Self {
            path: path.points.iter().map(|p| p.as_vec3().to_array()).collect(),
            dist: path.dist.iter().map(|&d| d as f32).collect(),
            along: along.iter().map(|&d| d as f32).collect(),
            stops: along
                .iter()
                .zip(calling)
                .map(|(&d, &i)| curb(world, &path, d, points[i].0).as_vec3().to_array())
                .collect(),
            legs: path.legs,
        };
        way.run_in();
        Some(way)
    }

    /// Begins the line before the first stop, since a bus takes up the trip on
    /// the way there.
    fn run_in(&mut self) {
        let [from, to] = [self.path[0], self.path[1]].map(Vec3::from);
        let ahead = (to - from).truncate().normalize_or_zero();
        let start = from - (ahead * RUN_IN).extend(0.0);
        self.dist.iter_mut().for_each(|d| *d += RUN_IN);
        self.along.iter_mut().for_each(|d| *d += RUN_IN);
        for l in &mut self.legs {
            (l.start, l.end) = (l.start + RUN_IN, l.end + RUN_IN);
        }
        if let Some(l) = self.legs.first_mut() {
            l.start = 0.0;
        }
        self.path.insert(0, start.to_array());
        self.dist.insert(0, 0.0);
    }
}

/// The edge of the street, right of the path, or `place` where the pavement
/// reaches farther than the lanes, e.g., in front of a store.
fn curb(world: &World, path: &RoadPath, dist: f64, place: DVec3) -> DVec3 {
    let (p, heading) = path.at(dist);
    let right = world
        .lane_for(p, Some(heading), Driver::Bus)
        .map_or(3.0, |hit| {
            let edge = &world.roads.edges[hit.edge.ix()];
            let drift = Drift::new(&world.roads, hit.edge);
            let sides = |lane| drift.sides(edge, lane, hit.dist);
            let (left, right) = sides(hit.lane);
            let middle = (left + right) / 2.0;
            if edge.lanes[hit.lane].forward {
                sides(edge.lanes.len() - 1).1 - middle
            } else {
                middle - sides(0).0
            }
        });
    let left = DVec2::from_angle(heading).perp();
    let aside = (p - place).truncate().dot(left);
    p - (left * right.max(aside.clamp(ASIDE.0, ASIDE.1))).extend(0.0)
}

/// What `lay` computed from `table` and the roads, from the cache `name` when
/// both are as before.  Fails without roads.
pub fn cached<T: Serialize + DeserializeOwned>(
    dir: &Path,
    name: &str,
    table: &str,
    lay: impl FnOnce(&World) -> Result<T>,
) -> Result<T> {
    let roads = files::stamp(&dir.join("pack/roads.bin")).context("no roads")?;
    let mut key = FxHasher::default();
    (VERSION, table, roads).hash(&mut key);
    let key = key.finish();
    let cache = rtd_render::cache_dir().join(name);
    if let Ok((of, ways)) = pack::load::<(u64, T)>(&cache)
        && of == key
    {
        return Ok(ways);
    }
    let ways = lay(&World::load(dir, StreamConfig::default())?)?;
    if let Err(e) = pack::save(&cache, &(key, &ways)) {
        tracing::warn!("{name} was not saved: {e:#}");
    }
    Ok(ways)
}

/// Every date of the feed.
pub fn dates(net: &Network) -> impl Iterator<Item = Date> + use<> {
    let ends = |pick: fn(&Service) -> u32| {
        let days = net.services.iter().map(pick);
        let (a, b) = days.fold((u32::MAX, 0), |(a, b), d| (a.min(d), b.max(d)));
        (calendar::from_ymd(a), calendar::from_ymd(b))
    };
    let (first, last) = (ends(|s| s.start_date).0, ends(|s| s.end_date).1);
    first.into_iter().flat_map(move |d| {
        d.series(Span::new().days(1))
            .take_while(move |d| last.is_some_and(|l| *d <= l))
    })
}
