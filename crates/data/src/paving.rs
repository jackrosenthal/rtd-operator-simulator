//! Tells concrete from asphalt on freeways and highways by the color in aerial photos.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use glam::DVec2;
use rtd_core::geo;
use rtd_core::world::*;

use crate::geom;
use crate::imagery::Source;
use crate::roads::{Edge, Roads};

/// Ways whose surface OpenStreetMap gets wrong.
pub const REVIEWED: &str = include_str!("../../../assets/network/freeway-surfaces.tsv");

/// Darker roads are asphalt, and brighter ones concrete.  In the photos of
/// September 2023, worn concrete and bleached asphalt fall between.
const ASPHALT: f64 = 132.0;
const CONCRETE: f64 = 165.0;

/// Applies the corrections, and returns how many edges changed.
pub fn correct(roads: &mut Roads) -> Result<usize> {
    let mut known: HashMap<i64, Surface> = HashMap::new();
    for line in REVIEWED.lines().filter(|l| !l.starts_with('#')).skip(1) {
        let mut f = line.split('\t');
        let way = f.next().unwrap_or("").parse().context(line)?;
        let surface = match f.next() {
            Some("concrete") => Surface::Concrete,
            Some("asphalt") => Surface::Asphalt,
            _ => bail!("freeway-surfaces.tsv: {line}"),
        };
        known.insert(way, surface);
    }
    let mut n = 0;
    for e in &mut roads.edges {
        if let Some(&s) = known.get(&e.way) {
            e.attr.surface = s;
            n += 1;
        }
    }
    Ok(n)
}

/// Brightness of the lanes at each sample, from 0 to 255.
fn samples(data: &Path, source: Source, e: &Edge) -> Result<Vec<f64>> {
    let cum = geom::cumulative(&e.pts);
    let len = cum[cum.len() - 1];
    let n = (len / 60.0).ceil().min(12.0);
    let mut seen = Vec::new();
    for k in 0..n as usize {
        let (p, t) = geom::point_at(&e.pts, &cum, (k as f64 + 0.5) * len / n);
        let photo = source.read(data, &[p - 25.0, p + 25.0], 0.6)?;
        for (j, l) in e.attr.lanes.iter().enumerate() {
            if !matches!(l.kind, LaneKind::Drive | LaneKind::Express) {
                continue;
            }
            for s in -8..=8 {
                let aside = geom::left(t) * f64::from(e.attr.lane_offset(j));
                let q = p - aside + t * f64::from(s) * 1.5;
                if let Some([r, g, b, _]) = photo.sample(photo.pixel(q)) {
                    seen.push(f64::from(0.3 * r + 0.59 * g + 0.11 * b));
                }
            }
        }
    }
    Ok(seen)
}

#[derive(Default)]
struct Way {
    seen: Vec<f64>,
    meters: f64,
    place: DVec2,
    label: String,
    tagged: Option<Surface>,
}

/// Prints the freeways whose surface the graph gets wrong, as lines for
/// `freeway-surfaces.tsv`.
pub fn report(data: &Path, roads: &Roads, source: Source) -> Result<()> {
    let next = AtomicUsize::new(0);
    let ways: Mutex<BTreeMap<i64, Way>> = Mutex::default();
    let work = || {
        while let Some(e) = roads.edges.get(next.fetch_add(1, Ordering::Relaxed)) {
            let a = &e.attr;
            let paved = matches!(a.surface, Surface::Concrete | Surface::Asphalt);
            if a.class > RoadClass::Trunk || a.tunnel || !paved {
                continue;
            }
            let Ok(seen) = samples(data, source, e) else {
                continue;
            };
            let name = a.ref_.or(a.name).map_or("", |n| &roads.names[n as usize]);
            let mut ways = ways.lock().expect("no panic");
            let w = ways.entry(e.way).or_default();
            w.seen.extend(seen);
            w.meters += geom::length(&e.pts);
            w.place = e.pts[e.pts.len() / 2];
            w.label = format!("{name}{}", if a.link { " ramp" } else { "" });
            w.tagged = Some(a.surface);
        }
    };
    // Reading photos waits inside a thread pool, where nested tasks pile up.
    std::thread::scope(|t| (0..6).for_each(|_| drop(t.spawn(work))));
    println!("way\tsurface\tbrightness\tmeters\tlat,lon\troad");
    for (id, mut w) in ways.into_inner().expect("no panic") {
        w.seen.sort_by(f64::total_cmp);
        let Some(&middle) = w.seen.get(w.seen.len() / 2) else {
            continue;
        };
        let (surface, word) = match middle {
            m if m < ASPHALT => (Surface::Asphalt, "asphalt"),
            m if m > CONCRETE => (Surface::Concrete, "concrete"),
            _ => continue,
        };
        if w.tagged != Some(surface) {
            let (lat, lon) = geo::unproject(w.place);
            println!(
                "{id}\t{word}\t{middle:.0}\t{:.0}\t{lat:.5},{lon:.5}\t{}",
                w.meters,
                w.label.trim()
            );
        }
    }
    Ok(())
}
