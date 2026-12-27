//! Reports on built packs, and draws maps of them.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Subcommand;
use glam::DVec2;
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::network::*;
use rtd_core::pack;
use rtd_core::world::*;
use rtd_world::surface::ribbon::travel;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

#[derive(Subcommand)]
pub enum Inspect {
    /// Count what the packs hold.
    Stats,
    /// Show a stop, given its GTFS ID or part of its name.
    Stop { query: String },
    /// Show a route's patterns and match quality, given its public name.
    Route { name: String },
    /// Show where trains of both directions share a track, or leave the graph.
    Tracks,
    /// Compare the road or track with the ground where people board, at every
    /// stop, and list the stops with a step that no real curb has.
    Boarding,
    /// List the trees and poles which stand closer to the pavement than 0.45 m
    /// where buses pull up to stops.
    Curbside,
    /// Show where shapes run back over themselves.
    Folds {
        /// List the matched roads around each place.
        #[arg(long)]
        legs: bool,
    },
    /// Count junctions which lie close together, and list those near a point.
    Junctions {
        /// Center, as `lat,lon` or a stop ID.
        #[arg(long, allow_hyphen_values = true)]
        at: Option<String>,
        #[arg(long, default_value_t = 150.0)]
        radius: f64,
    },
    /// Show a trip's stops, times, and block.
    Trip { id: String },
    /// Draw a map, seen from above.
    Map {
        /// Center, as `lat,lon` or a stop ID.
        #[arg(long, allow_hyphen_values = true)]
        at: String,
        /// Meters from the center to the edge.
        #[arg(long, default_value_t = 200.0)]
        radius: f64,
        #[arg(long, default_value_t = 1000)]
        size: u32,
        #[arg(long, short)]
        out: PathBuf,
        /// Draw only paths of one route.
        #[arg(long)]
        route: Option<String>,
        /// Shade by elevation instead of drawing land cover.
        #[arg(long)]
        relief: bool,
    },
    /// Print the OpenStreetMap objects near a point, from the build cache.
    Osm {
        /// Center, as `lat,lon` or a stop ID.
        #[arg(long, allow_hyphen_values = true)]
        at: String,
        #[arg(long, default_value_t = 20.0)]
        radius: f64,
        /// Only objects with this key.
        #[arg(long)]
        key: Option<String>,
    },
    /// Print the road and rail edges near a point, with their elevations and
    /// the terrain's, from the build cache.
    Edges {
        /// Centers, each as `lat,lon` or a stop ID.
        #[arg(long, allow_hyphen_values = true, required = true)]
        at: Vec<String>,
        #[arg(long, default_value_t = 20.0)]
        radius: f64,
    },
    /// Print the buildings near a point.
    Buildings {
        /// Center, as `lat,lon` or a stop ID.
        #[arg(long, allow_hyphen_values = true)]
        at: String,
        #[arg(long, default_value_t = 60.0)]
        radius: f64,
    },
    /// List the trees near points in a table.
    Trees {
        /// Center, as `lat,lon` or a stop ID.  Repeat for more places.
        #[arg(long, required = true, allow_hyphen_values = true)]
        at: Vec<String>,
        #[arg(long, default_value_t = 100.0)]
        radius: f64,
    },
    /// List the roads that bus paths take against traffic, busiest first.
    Against,
    /// List the nodes past which the lanes of a freeway step aside.
    Swerves {
        /// Least step to list, in meters.
        #[arg(long, default_value_t = 0.9)]
        least: f64,
    },
    /// List the freeways whose surface looks different in aerial photos.
    Surfaces {
        #[arg(long, value_enum, default_value = "naip")]
        source: crate::imagery::Source,
    },
    /// List the shoulders that buses may use, with the ramps that cross them.
    Shoulders,
    /// Compare the width of every road that buses use with DRCOG's pavement
    /// outlines, in a table with the worst first.
    Curbs {
        #[arg(long, default_value = "curbs.tsv")]
        out: PathBuf,
        /// Streets without buses, too.
        #[arg(long)]
        all: bool,
    },
    /// List the small raised islands and the false corners in the finished
    /// ground, in a table which tells whether DRCOG's outlines have an island
    /// there.
    Islands {
        /// Largest island to list, in square meters.
        #[arg(long, default_value_t = 60.0)]
        most: f64,
        #[arg(long, default_value = "islands.tsv")]
        out: PathBuf,
    },
    /// Read the lanes of bus streets from aerial photos into a table.
    Survey {
        #[arg(long, value_enum, default_value = "drapp")]
        source: crate::imagery::Source,
        /// Only streets with this many bus trips on a weekday.
        #[arg(long, default_value_t = 200)]
        trips: u32,
        /// Only streets with these names, whatever the number of trips.
        #[arg(long)]
        street: Vec<String>,
        /// Keep only rows which beat the map by this much, in the format of
        /// `assets/network/lanes-surveyed.tsv`.
        #[arg(long)]
        gain: Option<f64>,
        #[command(flatten)]
        tuning: crate::survey::Tuning,
        #[arg(long, default_value = "survey.tsv")]
        out: PathBuf,
    },
    /// Print elevations along a shape, given a route's public name.
    Profile {
        route: String,
        #[arg(long, default_value_t = 100.0)]
        step: f32,
        /// Only within 100 m of `lat,lon` or a stop ID.
        #[arg(long, allow_hyphen_values = true)]
        at: Option<String>,
    },
}

fn network(data: &Path) -> Result<Network> {
    pack::load(&data.join("pack/network.bin"))
}

pub fn run(data: &Path, cmd: Inspect) -> Result<()> {
    match cmd {
        Inspect::Stats => stats(data),
        Inspect::Stop { query } => stop(&network(data)?, &query),
        Inspect::Route { name } => route(data, &network(data)?, &name),
        Inspect::Tracks => crate::tracks::report(data),
        Inspect::Boarding => crate::boarding::check(data),
        Inspect::Curbside => crate::boarding::curbside(data),
        Inspect::Folds { legs } => crate::folds::report(data, legs),
        Inspect::Junctions { at, radius } => {
            let at = at.map(|a| center(&network(data)?, &a)).transpose()?;
            crate::crossings::report(data, at.map(|p| (p, radius)))
        }
        Inspect::Trip { id } => trip(&network(data)?, &id),
        Inspect::Map {
            at,
            radius,
            size,
            out,
            route,
            relief,
        } => {
            let net = network(data)?;
            let c = center(&net, &at)?;
            map(data, &net, c, radius, size, route.as_deref(), relief)?
                .save_png(&out)
                .with_context(|| out.display().to_string())
        }
        Inspect::Buildings { at, radius } => buildings(center(&network(data)?, &at)?, data, radius),
        Inspect::Trees { at, radius } => trees(&at, data, radius),
        Inspect::Edges { at, radius } => {
            let net = network(data)?;
            let raw = std::fs::read(data.join("cache/graph.bin"))?;
            let (roads, rails): (crate::roads::Roads, crate::rails::Rails) =
                postcard::from_bytes(&raw)?;
            let dem: crate::dem::Raster =
                postcard::from_bytes(&std::fs::read(data.join("cache/dem.bin"))?)?;
            let show = |c: glam::DVec2, label: String, pts: &[glam::DVec2], z: &[f64]| {
                if !pts
                    .windows(2)
                    .any(|w| crate::geom::seg_dist(c, w[0], w[1]).0 < radius)
                {
                    return;
                }
                let cum = crate::geom::cumulative(pts);
                let step = (pts.len() / 8).max(1);
                let shown: Vec<String> = (0..pts.len())
                    .filter(|i| i % step == 0 || i + 1 == pts.len())
                    .map(|i| format!("{:.0}m {:.1}/{:.1}", cum[i], z[i], dem.at(pts[i])))
                    .collect();
                println!("{label}: {}", shown.join(", "));
            };
            for at in &at {
                println!("at {at}");
                let c = center(&net, at)?;
                for (i, e) in roads.edges.iter().enumerate() {
                    let a = &e.attr;
                    let name = a.name.map_or("", |n| &roads.names[n as usize]);
                    let lanes: Vec<String> = a
                        .lanes
                        .iter()
                        .map(|l| {
                            let way = if l.forward { '>' } else { '<' };
                            format!("{:?}{way}{:.1}", l.kind, l.width)
                        })
                        .collect();
                    let lanes = lanes.join(" ");
                    show(
                        c,
                        format!(
                            "road {i} way {} {:?} {name} [{lanes}] layer {} bridge {} tunnel {} nodes {} {}",
                            e.way, a.class, a.layer, a.bridge, a.tunnel, a.from.0, a.to.0
                        ),
                        &e.pts,
                        &e.z,
                    );
                }
                for (i, e) in rails.edges.iter().enumerate() {
                    let a = &e.attr;
                    show(
                        c,
                        format!(
                            "rail {i} {:?} street {} layer {} bridge {} tunnel {} nodes {} {}",
                            a.kind, a.in_street, e.layer, a.bridge, a.tunnel, a.from.0, a.to.0
                        ),
                        &e.pts,
                        &e.z,
                    );
                }
            }
            Ok(())
        }
        Inspect::Osm { at, radius, key } => {
            let c = center(&network(data)?, &at)?;
            let raw = std::fs::read(data.join("cache/osm.bin"))?;
            let osm: crate::osm::Osm = postcard::from_bytes(&raw)?;
            let show = |what: &str, t: &crate::osm::Tags| {
                if !t.0.is_empty() && key.as_deref().is_none_or(|k| t.has(k)) {
                    let tags: Vec<String> = t.0.iter().map(|(k, v)| format!("{k}={v}")).collect();
                    println!("{what} {}", tags.join(" "));
                }
            };
            for (n, t) in &osm.node_tags {
                if osm.pos[*n as usize].distance(c) < radius {
                    show("node", t);
                }
            }
            for w in &osm.ways {
                let p = osm.points(w);
                if p.windows(2)
                    .any(|w| crate::geom::seg_dist(c, w[0], w[1]).0 < radius)
                {
                    show(&format!("way {}", w.id), &w.tags);
                }
            }
            Ok(())
        }
        Inspect::Against => crate::against::report(data),
        Inspect::Swerves { least } => {
            let raw = std::fs::read(data.join("cache/graph.bin"))?;
            let (roads, _): (crate::roads::Roads, crate::rails::Rails) =
                postcard::from_bytes(&raw)?;
            let graph = crate::build::pack_roads(&roads);
            let mut found = crate::glide::swerves(&roads, &graph, least);
            found.sort_by(|a, b| b.by.total_cmp(&a.by));
            println!("step_m\tlat\tlon\tlanes\tclass\tname");
            for f in found {
                let (lat, lon) = geo::unproject(f.at);
                let [a, b] = f.edges.map(|e| &roads.edges[e as usize].attr);
                let lanes = [a, b].map(|e| e.lanes.iter().filter(|l| travel(l.kind)).count());
                let name = a.name.or(b.name).map_or("", |n| &roads.names[n as usize]);
                println!(
                    "{:.2}\t{lat:.6}\t{lon:.6}\t{} to {}\t{:?}\t{name}",
                    f.by, lanes[0], lanes[1], a.class
                );
            }
            Ok(())
        }
        Inspect::Surfaces { source } => {
            let raw = std::fs::read(data.join("cache/graph.bin"))?;
            let (roads, _): (crate::roads::Roads, crate::rails::Rails) =
                postcard::from_bytes(&raw)?;
            crate::paving::report(data, &roads, source)
        }
        Inspect::Shoulders => crate::shoulders::report(&pack::load(&data.join("pack/roads.bin"))?),
        Inspect::Curbs { out, all } => crate::curbs::report(data, &out, all),
        Inspect::Islands { most, out } => crate::islands::report(data, most, &out),
        Inspect::Survey {
            source,
            trips,
            street,
            gain,
            tuning,
            out,
        } => crate::survey::run(data, source, trips, &street, gain, tuning, &out),
        Inspect::Profile { route, step, at } => {
            profile(&network(data)?, &route, step, at.as_deref())
        }
    }
}

fn latlon(p: [f32; 3]) -> String {
    let (lat, lon) = geo::unproject(DVec2::new(p[0] as f64, p[1] as f64));
    format!("{lat:.6},{lon:.6} z={:.1}", p[2])
}

pub fn center(net: &Network, at: &str) -> Result<DVec2> {
    if let Some((lat, lon)) = at.split_once(',') {
        return Ok(geo::project(lat.trim().parse()?, lon.trim().parse()?));
    }
    let s = net
        .stops
        .iter()
        .find(|s| s.id == at)
        .context("no such stop")?;
    Ok(DVec2::new(s.pos[0] as f64, s.pos[1] as f64))
}

/// Meters between the lowest wall of a building and the ground under that
/// wall, as drawn from the tile's grid.
fn float(t: &Tile, b: &Building) -> f64 {
    let (cell, n) = (TILE_SIZE / TERRAIN_CELLS as f64, TERRAIN_CELLS + 1);
    let ground = |p: DVec2| {
        let q = ((p - t.id.origin()) / cell).clamp(DVec2::ZERO, DVec2::splat(n as f64 - 1.001));
        let (i, j, f) = (q.x as usize, q.y as usize, q.fract());
        let z = |a: usize, b: usize| t.terrain[(j + b) * n + i + a] as f64;
        let low = z(0, 0) + (z(1, 0) - z(0, 0)) * f.x;
        low + (z(0, 1) + (z(1, 1) - z(0, 1)) * f.x - low) * f.y
    };
    b.footprint
        .outer
        .iter()
        .map(|p| b.base as f64 - ground(DVec2::new(p[0] as f64, p[1] as f64)))
        .fold(f64::MIN, f64::max)
}

fn buildings(c: DVec2, data: &Path, radius: f64) -> Result<()> {
    let reach = DVec2::splat(radius);
    let (lo, hi) = (TileId::containing(c - reach), TileId::containing(c + reach));
    for (x, y) in (lo.x..=hi.x).flat_map(|x| (lo.y..=hi.y).map(move |y| (x, y))) {
        let Ok(t) = pack::load::<Tile>(&pack::tile_path(data, TileId { x, y })) else {
            continue;
        };
        for b in &t.buildings {
            let outer: Vec<DVec2> = b
                .footprint
                .outer
                .iter()
                .map(|p| DVec2::new(p[0] as f64, p[1] as f64))
                .collect();
            let m = outer.iter().sum::<DVec2>() / outer.len() as f64;
            if m.distance(c) > radius {
                continue;
            }
            let (lat, lon) = geo::unproject(m);
            println!(
                "{lat:.5},{lon:.5} {:?} {:?} {:.0} m2, base {:.1}, {:+.1} m from the ground, walls {:.1} to {:.1} m {}",
                b.kind,
                b.roof,
                crate::geom::signed_area(&outer).abs(),
                b.base,
                float(&t, b),
                b.min_height,
                b.height,
                b.name.as_deref().unwrap_or("")
            );
        }
    }
    Ok(())
}

fn trees(at: &[String], data: &Path, radius: f64) -> Result<()> {
    let net = network(data)?;
    println!("place\tlat\tlon\teast\tnorth\theight\tconifer\tcrown");
    for at in at {
        let c = center(&net, at)?;
        let reach = DVec2::splat(radius);
        let (lo, hi) = (TileId::containing(c - reach), TileId::containing(c + reach));
        for (x, y) in (lo.x..=hi.x).flat_map(|x| (lo.y..=hi.y).map(move |y| (x, y))) {
            let Ok(t) = pack::load::<Tile>(&pack::tile_path(data, TileId { x, y })) else {
                continue;
            };
            for p in &t.props {
                let PropKind::Tree {
                    height,
                    conifer,
                    crown,
                } = p.kind
                else {
                    continue;
                };
                let q = DVec2::new(p.pos[0] as f64, p.pos[1] as f64);
                let d = q - c;
                if d.length() < radius {
                    let (lat, lon) = geo::unproject(q);
                    println!(
                        "{at}\t{lat:.6}\t{lon:.6}\t{:.1}\t{:.1}\t{height}\t{conifer}\t{crown}",
                        d.x, d.y
                    );
                }
            }
        }
    }
    Ok(())
}

fn stats(data: &Path) -> Result<()> {
    let size = |p: &str| -> f64 {
        std::fs::metadata(data.join("pack").join(p)).map_or(0.0, |m| m.len() as f64 / 1e6)
    };
    let net = network(data)?;
    println!(
        "network.bin {:.1} MB, feed {}",
        size("network.bin"),
        net.feed_version
    );
    println!(
        "  {} routes, {} stops, {} shapes ({} points), {} patterns, {} timings, {} trips, {} blocks",
        net.routes.len(),
        net.stops.len(),
        net.shapes.len(),
        net.shapes.iter().map(|s| s.path.len()).sum::<usize>(),
        net.patterns.len(),
        net.timings.len(),
        net.trips.len(),
        net.blocks.len()
    );
    let roads: RoadGraph = pack::load(&data.join("pack/roads.bin"))?;
    let points: usize = roads.edges.iter().map(|e| e.points.len()).sum();
    println!(
        "roads.bin {:.1} MB: {} nodes, {} edges ({points} points), {} junctions",
        size("roads.bin"),
        roads.nodes.len(),
        roads.edges.len(),
        roads.junctions.len()
    );
    let mut by_class = std::collections::BTreeMap::new();
    for e in &roads.edges {
        let c = by_class.entry(e.class).or_insert((0, 0.0));
        c.0 += 1;
        c.1 += e
            .points
            .windows(2)
            .map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]) as f64)
            .sum::<f64>();
    }
    for (c, (n, len)) in by_class {
        println!("  {c:?}: {n} edges, {:.0} km", len / 1000.0);
    }
    let count = |f: &dyn Fn(&Junction) -> bool| roads.junctions.iter().filter(|j| f(j)).count();
    println!(
        "  junctions: {} signals, {} all-way, {} minor stop, {} yield",
        count(&|j| j.control == Control::Signal),
        count(&|j| j.control == Control::AllWayStop),
        count(&|j| j.control == Control::MinorStop),
        count(&|j| j.control == Control::Yield)
    );
    let rails: RailGraph = pack::load(&data.join("pack/rails.bin"))?;
    println!(
        "rails.bin {:.1} MB: {} edges",
        size("rails.bin"),
        rails.edges.len()
    );
    let (mut n, mut bytes, mut buildings, mut largest) = (0, 0, 0, (0, String::new()));
    let (mut raised, mut floating) = (0, [0; 3]);
    let mut props = std::collections::BTreeMap::new();
    for f in std::fs::read_dir(data.join("pack/tiles"))? {
        let f = f?;
        let len = f.metadata()?.len();
        n += 1;
        bytes += len;
        if len > largest.0 {
            largest = (len, f.file_name().to_string_lossy().into_owned());
        }
        let t: Tile = pack::load(&f.path())?;
        buildings += t.buildings.len();
        for b in &t.buildings {
            let gap = float(&t, b);
            raised += usize::from(b.min_height > 0.5);
            for (n, limit) in floating.iter_mut().zip([0.3, 1.0, 3.0]) {
                *n += usize::from(gap > limit);
            }
        }
        for p in &t.props {
            let name = format!("{:?}", p.kind);
            let name = name.split([' ', '{']).next().unwrap_or("").to_owned();
            *props.entry(name).or_insert(0usize) += 1;
        }
    }
    println!(
        "tiles {:.0} MB: {n} tiles, {buildings} buildings, largest {} ({} KB)",
        bytes as f64 / 1e6,
        largest.1,
        largest.0 / 1000
    );
    println!(
        "  {raised} building parts start above their base, and {}, {}, and {} buildings \
         float over 0.3, 1, and 3 m above the ground",
        floating[0], floating[1], floating[2]
    );
    for (k, n) in props {
        println!("  {k}: {n}");
    }
    let h: Horizon = pack::load(&data.join("pack/horizon.bin"))?;
    println!(
        "horizon.bin {:.1} MB: {}x{}",
        size("horizon.bin"),
        h.width,
        h.height
    );
    Ok(())
}

fn stop(net: &Network, query: &str) -> Result<()> {
    let q = query.to_lowercase();
    for (i, s) in net.stops.iter().enumerate() {
        if s.id != query && !s.name.to_lowercase().contains(&q) {
            continue;
        }
        let mut routes: Vec<&str> = net
            .patterns
            .iter()
            .filter(|p| p.stops.iter().any(|x| x.stop.ix() == i))
            .map(|p| net.routes[p.route.ix()].short_name.as_str())
            .collect();
        routes.sort();
        routes.dedup();
        println!(
            "{} {} ({}) {} gate={:?} routes={routes:?}",
            s.id,
            s.name,
            s.desc,
            latlon(s.pos),
            s.gate
        );
    }
    Ok(())
}

fn route(data: &Path, net: &Network, name: &str) -> Result<()> {
    for p in &net.patterns {
        let r = &net.routes[p.route.ix()];
        if r.short_name != name {
            continue;
        }
        let shape = &net.shapes[p.shape.ix()];
        println!(
            "{} direction {} to {}: {} stops, {:.1} km, shape {}, {} legs, {:.0} m off the graph",
            r.id,
            p.direction,
            p.headsign,
            p.stops.len(),
            shape.dist.last().unwrap_or(&0.0) / 1000.0,
            shape.id,
            shape.legs.len(),
            shape
                .legs
                .iter()
                .filter(|l| l.edge.is_none())
                .map(|l| l.end - l.start)
                .sum::<f32>()
        );
    }
    if let Ok(report) = std::fs::read_to_string(data.join("cache/match-report.tsv")) {
        for (i, l) in report.lines().enumerate() {
            if i == 0 || l.split('\t').next() == Some(name) {
                println!("{l}");
            }
        }
    }
    Ok(())
}

fn trip(net: &Network, id: &str) -> Result<()> {
    let t = net
        .trips
        .iter()
        .find(|t| t.id == id)
        .context("no such trip")?;
    let p = &net.patterns[t.pattern.ix()];
    println!(
        "route {} to {}, service {}, block {}",
        net.routes[p.route.ix()].short_name,
        p.headsign,
        net.services[t.service.ix()].id,
        net.blocks[t.block.ix()].label
    );
    for (s, (_, dep)) in p.stops.iter().zip(&net.timings[t.timing.ix()].0) {
        println!(
            "{} {:8.0} m {}{}",
            t.start + *dep,
            s.dist,
            net.stops[s.stop.ix()].name,
            if s.timepoint { " *" } else { "" }
        );
    }
    println!("block trips:");
    for b in &net.blocks[t.block.ix()].trips {
        let b = &net.trips[b.ix()];
        let p = &net.patterns[b.pattern.ix()];
        println!(
            "  {} {} {} to {} ({})",
            b.start,
            b.id,
            net.routes[p.route.ix()].short_name,
            p.headsign,
            net.services[b.service.ix()].id
        );
    }
    Ok(())
}

fn profile(net: &Network, name: &str, step: f32, at: Option<&str>) -> Result<()> {
    let at = at.map(|a| center(net, a)).transpose()?;
    let near =
        |p: &[f32; 3]| at.is_none_or(|a| a.distance(DVec2::new(p[0] as f64, p[1] as f64)) < 100.0);
    let s = net
        .patterns
        .iter()
        .filter(|p| net.routes[p.route.ix()].short_name == name)
        .map(|p| &net.shapes[p.shape.ix()])
        .find(|s| s.path.iter().any(near))
        .context("no such route there")?;
    println!("shape {}", s.id);
    let mut next = 0.0;
    let mut last: Option<(f32, f32)> = None;
    for (q, &d) in s.path.iter().zip(&s.dist) {
        if d >= next && near(q) {
            let grade = last.map_or(0.0, |(ld, lz)| 100.0 * (q[2] - lz) / (d - ld).max(0.1));
            let edge = s
                .legs
                .iter()
                .find(|l| l.end >= d)
                .and_then(|l| l.edge)
                .map_or("off the graph".into(), |e| format!("edge {e}"));
            println!("{d:8.0} m {} {grade:+.1}% {edge}", latlon(*q));
            last = Some((d, q[2]));
            next = d + step;
        }
    }
    Ok(())
}

struct Canvas {
    map: Pixmap,
    at: Transform,
    scale: f32,
}

impl Canvas {
    fn path(pts: &[DVec2], c: DVec2, close: bool) -> Option<tiny_skia::Path> {
        let mut b = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            let p = *p - c;
            if i == 0 {
                b.move_to(p.x as f32, p.y as f32);
            } else {
                b.line_to(p.x as f32, p.y as f32);
            }
        }
        if close {
            b.close();
        }
        b.finish()
    }

    fn paint(rgb: u32, alpha: u8) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, alpha);
        p
    }

    fn fill(&mut self, pts: &[DVec2], c: DVec2, rgb: u32) {
        if let Some(p) = Self::path(pts, c, true) {
            self.map
                .fill_path(&p, &Self::paint(rgb, 255), FillRule::EvenOdd, self.at, None);
        }
    }

    fn line(&mut self, pts: &[DVec2], c: DVec2, width: f64, rgb: u32, alpha: u8) {
        let stroke = Stroke {
            width: (width as f32).max(0.7 / self.scale),
            line_cap: LineCap::Butt,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        if let Some(p) = Self::path(pts, c, false) {
            self.map
                .stroke_path(&p, &Self::paint(rgb, alpha), &stroke, self.at, None);
        }
    }

    fn dot(&mut self, p: DVec2, c: DVec2, r: f64, rgb: u32) {
        let p = p - c;
        if let Some(path) = PathBuilder::from_circle(p.x as f32, p.y as f32, r as f32) {
            self.map.fill_path(
                &path,
                &Self::paint(rgb, 255),
                FillRule::Winding,
                self.at,
                None,
            );
        }
    }
}

fn offset(p: &[DVec2], d: f64) -> Vec<DVec2> {
    (0..p.len())
        .map(|i| {
            let t = (p[(i + 1).min(p.len() - 1)] - p[i.saturating_sub(1)]).normalize_or(DVec2::X);
            p[i] - crate::geom::left(t) * d
        })
        .collect()
}

fn map(
    data: &Path,
    net: &Network,
    c: DVec2,
    radius: f64,
    size: u32,
    only: Option<&str>,
    relief: bool,
) -> Result<Pixmap> {
    let scale = size as f32 / (2.0 * radius as f32);
    let mut cv = Canvas {
        map: Pixmap::new(size, size).context("bad size")?,
        at: Transform::from_row(
            scale,
            0.0,
            0.0,
            -scale,
            size as f32 / 2.0,
            size as f32 / 2.0,
        ),
        scale,
    };
    cv.map.fill(Color::from_rgba8(205, 200, 180, 255));
    let flat = |p: &[[f32; 3]]| -> Vec<DVec2> {
        p.iter()
            .map(|q| DVec2::new(q[0] as f64, q[1] as f64))
            .collect()
    };
    let ring = |p: &[[f32; 2]]| -> Vec<DVec2> {
        p.iter()
            .map(|q| DVec2::new(q[0] as f64, q[1] as f64))
            .collect()
    };
    let (lo, hi) = (
        TileId::containing(c - radius),
        TileId::containing(c + radius),
    );
    let mut tiles: Vec<Tile> = Vec::new();
    for x in lo.x..=hi.x {
        for y in lo.y..=hi.y {
            if let Ok(t) = pack::load(&pack::tile_path(data, TileId { x, y })) {
                tiles.push(t);
            }
        }
    }
    use AreaKind::*;
    for t in &tiles {
        if relief {
            let cell = TILE_SIZE / TERRAIN_CELLS as f64;
            let w = TERRAIN_CELLS + 1;
            for j in 0..TERRAIN_CELLS {
                for i in 0..TERRAIN_CELLS {
                    let z = |a: usize, b: usize| t.terrain[(j + b) * w + i + a];
                    let shade = 150.0 + (z(0, 1) - z(1, 0)) * 40.0;
                    let g = shade.clamp(30.0, 255.0) as u32;
                    let o = t.id.origin() + DVec2::new(i as f64, j as f64) * cell;
                    let q = [
                        o,
                        o + DVec2::new(cell, 0.0),
                        o + cell,
                        o + DVec2::new(0.0, cell),
                    ];
                    cv.fill(&q, c, g << 16 | g << 8 | g);
                }
            }
        }
        for a in t.areas.iter().filter(|a| !relief || a.kind == Platform) {
            let rgb = match a.kind {
                Grass | Park | Sport | Cemetery => 0xB5CF9C,
                Forest => 0x8FB57C,
                Scrub | Farmland => 0xC4C79A,
                Water => 0x8FB8DE,
                Parking => 0xBDBDBD,
                GravelLot => 0xCFC6B0,
                Plaza => 0xD9D2C5,
                Platform => 0xE8B07A,
                Residential => 0xDAD5CB,
                Commercial => 0xDDCFCB,
                Industrial | Railway | Construction => 0xCFC8D6,
                Airfield => 0xD5D8D0,
                Driveway => 0xC9C6C0,
                Roadway => 0x8A8D92,
            };
            cv.fill(&ring(&a.shape.outer), c, rgb);
        }
        for h in &t.holes {
            cv.fill(&ring(&h.outer), c, 0x5A4A42);
        }
    }
    let roads: RoadGraph = pack::load(&data.join("pack/roads.bin"))?;
    let visible = |p: &[[f32; 3]]| {
        p.windows(2).any(|w| {
            let a = DVec2::new(w[0][0] as f64, w[0][1] as f64);
            let b = DVec2::new(w[1][0] as f64, w[1][1] as f64);
            crate::geom::seg_dist(c, a, b).0 < radius * 1.5
        })
    };
    let mut edges: Vec<&RoadEdge> = roads.edges.iter().filter(|e| visible(&e.points)).collect();
    edges.sort_by_key(|e| (e.layer, std::cmp::Reverse(e.class)));
    for t in &tiles {
        for b in &t.buildings {
            cv.fill(
                &ring(&b.footprint.outer),
                c,
                if b.kind == BuildingKind::House {
                    0xA88F7A
                } else {
                    0x9A8578
                },
            );
        }
    }
    for e in &edges {
        let p = flat(&e.points);
        let w = e.width() as f64;
        if e.class > RoadClass::Busway {
            cv.line(&p, c, w, 0xE6DDCB, 255);
            continue;
        }
        if e.bridge {
            cv.line(&p, c, w + 1.6, 0x303030, 255);
        }
        let alpha = if e.tunnel { 90 } else { 255 };
        for (i, l) in e.lanes.iter().enumerate() {
            let rgb = match l.kind {
                LaneKind::Drive if e.class == RoadClass::Busway => 0x9A5A5A,
                LaneKind::Drive if l.forward => 0x6E7278,
                LaneKind::Drive => 0x62666C,
                LaneKind::Bus => 0xB04A4A,
                LaneKind::Bike => 0x5C9A62,
                LaneKind::Parking => 0x8D8F92,
                LaneKind::CenterTurn => 0xA79A55,
                LaneKind::Express => 0x7A5FA8,
                LaneKind::Shoulder | LaneKind::Median => 0x9A9C9E,
            };
            let q = offset(&p, e.lane_offset(i) as f64);
            cv.line(&q, c, l.width as f64 - 0.12, rgb, alpha);
            if l.turns != 0 && radius < 400.0 {
                let q = if l.forward {
                    q
                } else {
                    q.into_iter().rev().collect()
                };
                let cum = crate::geom::cumulative(&q);
                let total = cum[cum.len() - 1];
                if total > 6.0 {
                    let (p, d) = crate::geom::point_at(&q, &cum, total - 5.0);
                    for (bit, dir) in [
                        (TURN_LEFT, crate::geom::left(d)),
                        (TURN_THROUGH, d),
                        (TURN_RIGHT, -crate::geom::left(d)),
                    ] {
                        if l.turns & bit != 0 {
                            cv.line(&[p - d * 2.0, p, p + dir * 1.6], c, 0.3, 0xFFFFFF, 255);
                        }
                    }
                }
            }
        }
    }
    let rails: RailGraph = pack::load(&data.join("pack/rails.bin"))?;
    for e in rails.edges.iter().filter(|e| visible(&e.points)) {
        let rgb = match e.kind {
            RailKind::LightRail => 0x2A2A60,
            RailKind::CommuterRail => 0x602A2A,
            RailKind::Freight => 0x404040,
        };
        cv.line(
            &flat(&e.points),
            c,
            1.4,
            rgb,
            if e.tunnel { 90 } else { 255 },
        );
    }
    for t in &tiles {
        for p in &t.props {
            let q = DVec2::new(p.pos[0] as f64, p.pos[1] as f64);
            let (r, rgb) = match &p.kind {
                PropKind::Tree { height, .. } => (*height as f64 * 0.12, 0x4E8A46),
                PropKind::TrafficSignal => (0.9, 0x20C040),
                PropKind::StopSign => (0.9, 0xE01010),
                PropKind::YieldSign => (0.9, 0xF0A010),
                PropKind::StreetLight => (0.5, 0xF5E050),
                PropKind::CatenaryPole => (0.5, 0x101010),
                PropKind::CrossingGate => (0.9, 0xF050F0),
                PropKind::BusShelter => (1.3, 0x30D0D0),
                _ => continue,
            };
            cv.dot(q, c, r, rgb);
            if matches!(p.kind, PropKind::TrafficSignal | PropKind::StopSign) {
                let h = DVec2::from_angle(p.heading as f64);
                cv.line(&[q, q + h * 3.0], c, 0.3, rgb, 255);
            }
        }
    }
    let mut drawn = std::collections::HashSet::new();
    let mut stops = std::collections::HashSet::new();
    for p in &net.patterns {
        let r = &net.routes[p.route.ix()];
        if only.is_some_and(|o| o != r.short_name) {
            continue;
        }
        let s = &net.shapes[p.shape.ix()];
        stops.extend(p.stops.iter().map(|s| s.stop.ix()));
        if drawn.insert(p.shape) && visible(&s.path) {
            let rgb = if r.mode == Mode::Bus {
                0x0050FF
            } else {
                0xFF7000
            };
            cv.line(&flat(&s.path), c, 0.45, rgb, 200);
            for x in &p.stops {
                let k = s
                    .dist
                    .partition_point(|d| *d < x.dist)
                    .clamp(1, s.dist.len() - 1);
                let t = (x.dist - s.dist[k - 1]) / (s.dist[k] - s.dist[k - 1]).max(0.01);
                let f = flat(&s.path[k - 1..=k]);
                cv.dot(f[0].lerp(f[1], t as f64), c, 0.7, 0x00FFFF);
            }
        }
    }
    for i in stops {
        let p = net.stops[i].pos;
        cv.dot(DVec2::new(p[0] as f64, p[1] as f64), c, 1.0, 0xFFFFFF);
    }
    Ok(cv.map)
}
