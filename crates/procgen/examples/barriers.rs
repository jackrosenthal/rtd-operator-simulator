//! Lists the places where the barrier of a freeway steps sideways.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use glam::{DVec2, Vec2, Vec3, Vec3Swizzles};
use rayon::prelude::*;
use rtd_core::geo::{self, TileId};
use rtd_core::pack;
use rtd_core::world::{RailGraph, RoadClass, RoadGraph};
use rtd_procgen::median;
use rtd_world::surface::SurfaceBuilder;

#[derive(Parser)]
struct Args {
    /// Data directory that holds `pack/`.
    #[arg(long, default_value_os_t = pack::data_dir())]
    data: PathBuf,
    /// Least sideways step to list, in meters.
    #[arg(long, default_value_t = 0.3)]
    step: f32,
}

/// Longest piece of barrier which can hold a step.
const PIECE: f32 = 12.0;
/// How far along, and how far aside, a barrier goes on after a break.
const BREAK: [f32; 2] = [15.0, 5.0];

fn main() -> Result<()> {
    let args = Args::parse();
    let load = |name: &str| args.data.join("pack").join(name);
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&load("roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&load("rails.bin"))?);
    let surfaces = SurfaceBuilder::new(roads.clone(), rails);
    let at = |p: [f32; 3]| DVec2::new(p[0].into(), p[1].into());
    let mut tiles = BTreeSet::new();
    for e in roads
        .edges
        .iter()
        .filter(|e| e.class == RoadClass::Motorway)
    {
        for w in e.points.windows(2) {
            let (a, z) = (at(w[0]), at(w[1]));
            let count = (a.distance(z) / 100.0).ceil().max(1.0) as usize;
            for k in 0..=count {
                let t = TileId::containing(a.lerp(z, k as f64 / count as f64));
                tiles.insert((t.x, t.y));
            }
        }
    }
    let name = |p: DVec2| {
        let near = surfaces.edges_within(p - 40.0, p + 40.0);
        let mut near = near.iter().map(|e| &roads.edges[e.ix()]);
        near.find_map(|e| e.name.filter(|_| e.class == RoadClass::Motorway))
            .map_or("unnamed", |n| roads.names[n as usize].as_str())
    };
    let mut found: Vec<(f32, &str, DVec2, &str)> = tiles
        .into_par_iter()
        .flat_map_iter(|(x, y)| {
            let origin = TileId { x, y }.origin();
            let lines = median::lines(&surfaces, origin);
            let steps = lines.iter().flat_map(|l| steps(l)).map(|s| (s, "step"));
            let breaks = breaks(&lines).into_iter().map(|s| (s, "break"));
            let held = |p: Vec2| p.cmpge(Vec2::ZERO).all() && p.cmplt(Vec2::splat(512.0)).all();
            let all: Vec<_> = steps
                .chain(breaks)
                .filter(|((p, aside), _)| held(*p) && *aside > args.step)
                .map(|((p, aside), kind)| {
                    let p = origin + p.as_dvec2();
                    (aside, name(p), p, kind)
                })
                .collect();
            all
        })
        .collect();
    let mut totals: BTreeMap<&str, [usize; 2]> = BTreeMap::new();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (aside, name, p, kind) in &found {
        let (lat, lon) = geo::unproject(*p);
        println!("{aside:.2} m\t{kind}\t{lat:.5},{lon:.5}\t{name}");
        totals.entry(name).or_default()[usize::from(*kind == "break")] += 1;
    }
    for (name, [steps, breaks]) in totals {
        println!("{name}: {steps} steps, {breaks} breaks");
    }
    println!("{} in all", found.len());
    Ok(())
}

/// How far each short piece leads aside from the way of the pieces around.
fn steps(line: &[Vec3]) -> Vec<(Vec2, f32)> {
    (1..line.len())
        .filter_map(|i| {
            let (a, z) = (line[i - 1].xy(), line[i].xy());
            let (from, to) = (i.saturating_sub(4), (i + 3).min(line.len() - 1));
            let way = (line[to] - line[from]).xy().normalize_or_zero();
            (a.distance(z) < PIECE).then(|| (a.midpoint(z), (z - a).perp_dot(way).abs()))
        })
        .collect()
}

/// Ends of a line with the start of another a little farther along and aside.
fn breaks(lines: &[Vec<Vec3>]) -> Vec<(Vec2, f32)> {
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let [.., before, end] = l[..] else { continue };
        let way = (end - before).xy().normalize_or_zero();
        for (j, o) in lines.iter().enumerate() {
            let to = (o[0] - end).xy();
            let (along, aside) = (to.dot(way), to.perp_dot(way).abs());
            if i != j && (-BREAK[0]..BREAK[0]).contains(&along) && aside < BREAK[1] {
                out.push((end.xy(), aside));
            }
        }
    }
    out
}
