//! Finds how round the curbs at corners are, from DRCOG's pavement.

use std::collections::HashSet;
use std::sync::Arc;

use anyhow::{Context, Result};
use glam::DVec2;
use rayon::prelude::*;
use rtd_core::geo;
use rtd_core::world::RoadGraph;
use rtd_world::surface::{SurfaceBuilder, junction::Corner};
use serde::Deserialize;
use tracing::{info, warn};

use crate::curbs::{self, Curbs};
use crate::pavement::Shapes;
use crate::roads::RoadsExt;

/// Radius where the driveways which buses use meet a street, by aerial photos.
const DRIVE: f64 = 7.0;
const MEASURED: &str = include_str!("../../../assets/network/corner-radii.toml");

#[derive(Deserialize)]
struct File {
    corner: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    place: String,
    /// Latitude and longitude.
    at: [f64; 2],
    radius: f64,
}

/// [`RoadGraph::corners`].
pub type Radii = Vec<[f32; 2]>;

/// Returns the radii for a graph.  Buses run on the edges `ridden`,
/// and the survey shows the streets `rebuilt` as they were before.
pub fn measure(
    graph: RoadGraph,
    ridden: &HashSet<usize>,
    rebuilt: &HashSet<usize>,
    outlines: &Shapes,
) -> Result<Radii> {
    let graph = Arc::new(graph);
    let surface = SurfaceBuilder::new(graph.clone(), Arc::default());
    // Buses turn into some driveways.
    let drives = |c: &Corner| {
        let [a, b] = c.streets.map(|(e, _)| e.ix());
        let street = |e: usize| graph.edges[e].class.street();
        ridden.contains(&a) && ridden.contains(&b) && (street(a) || street(b))
    };
    let corners: Vec<Corner> = (surface.curves())
        .filter(|c| !c.minor || drives(c))
        .collect();
    let spots: Vec<[DVec2; 2]> = corners.iter().map(|c| [c.tip, c.from]).collect();
    let near = curbs::cells(spots.iter().map(|s| &s[..]));
    let survey = Curbs::new(outlines, &near);
    let surveyed = |c: &Corner| !c.streets.iter().any(|(e, _)| rebuilt.contains(&e.ix()));
    let mut radii: Vec<Option<f64>> = corners
        .par_iter()
        .map(|c| radius(c, &survey).filter(|_| surveyed(c)))
        .collect();
    for (i, r) in by_eye(&corners)? {
        radii[i] = Some(r);
    }
    let mut out = vec![[0.0; 2]; graph.edges.len()];
    for (c, r) in corners.iter().zip(&radii) {
        let (street, start) = c.streets[0];
        let guess = if c.minor { DRIVE } else { 0.0 };
        out[street.ix()][usize::from(!start)] = r.unwrap_or(guess) as f32;
    }
    let mut known: Vec<f64> = radii.iter().flatten().copied().collect();
    known.sort_unstable_by(f64::total_cmp);
    let share = |q: f64| {
        known
            .get((known.len() as f64 * q) as usize)
            .copied()
            .unwrap_or(0.0)
    };
    let minor = corners.iter().filter(|c| c.minor).count();
    info!(
        "{} of {} corners as round as surveyed, {:.1}, {:.1}, and {:.1} m at 10, 50, and 90 %; \
         {minor} of driveways with buses",
        known.len(),
        corners.len(),
        share(0.1),
        share(0.5),
        share(0.9)
    );
    Ok(out)
}

/// Corners from `corner-radii.toml`, and the radius of each.  A graph of a small
/// area lacks some.
fn by_eye(corners: &[Corner]) -> Result<Vec<(usize, f64)>> {
    /// Meters by which the lanes may have moved since.
    const NEAR: f64 = 4.0;
    let file: File = toml::from_str(MEASURED).context("corner-radii.toml")?;
    let find = |e: Entry| {
        let at = geo::project(e.at[0], e.at[1]);
        let far = |i: &usize| corners[*i].tip.distance(at);
        let near = (0..corners.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
        let found = near.filter(|i| far(i) < NEAR);
        if found.is_none() {
            warn!("no corner at {}", e.place);
        }
        found.map(|i| (i, e.radius))
    };
    Ok(file.corner.into_iter().filter_map(find).collect())
}

/// The radius of an arc between both straight curbs whose middle lies on the
/// surveyed curb.
fn radius(c: &Corner, survey: &Curbs) -> Option<f64> {
    /// Meters before the tip where the pavement of the intersection lies.
    const BEFORE: f64 = 4.0;
    const FARTHEST: f64 = 25.0;
    const LEAST: f64 = 0.5;
    const MOST: f64 = 20.0;
    /// Below that, streets run too straight to tell the radius.
    const DEPTH: f64 = 0.08;
    /// Where the survey has to know both streets: meters from the tip, and from
    /// the curb.
    const ALONG: f64 = 15.0;
    const INSIDE: f64 = 2.0;
    let depth = 1.0 / (c.angle / 2.0).sin() - 1.0;
    let [a, b] = [c.from, c.to].map(|p| (p - c.tip).normalize_or_zero());
    let surveyed = survey.holds(c.tip + a * ALONG - a.perp() * INSIDE, a)
        && survey.holds(c.tip + b * ALONG + b.perp() * INSIDE, b);
    if depth < DEPTH || !surveyed {
        return None;
    }
    let curb = survey.ahead(c.tip - c.away * BEFORE, c.away, BEFORE + FARTHEST)?;
    let radius = (curb - BEFORE) / depth;
    (radius < MOST * 1.5).then_some(radius.clamp(LEAST, MOST))
}
