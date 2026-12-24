//! Measures the color and pitch of roofs from NAIP photos of the packed
//! buildings.  `build` reads the results, so run it again afterward.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use glam::{DVec2, IVec2};
use rayon::prelude::*;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::network::Network;
use rtd_core::pack;
use rtd_core::world::{self, Building, BuildingKind, Tile};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::geom;
use crate::imagery::Source;

const FILE: &str = "roofs.bin";
/// Meters from a driven path to the farthest roof measured.
const VIEW: f64 = 500.0;
/// Meters between samples.
const STEP: f64 = 0.6;
/// Tiles along each side of the area measured from one photo.
const SIDE: i32 = 4;
/// Linear reflectance of a surface which the photo shows as white, from asphalt
/// and concrete streets of known brightness.
const WHITE: f32 = 0.75;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Roof {
    center: [f32; 2],
    pub color: [u8; 3],
    /// How much brighter the faces turned to the sun are than the mean.  About
    /// 0 on a flat roof.
    slope: f32,
}

/// A roof before the direction of the sun is known.
struct Sample {
    center: DVec2,
    color: [u8; 3],
    slope: DVec2,
    home: bool,
}

pub struct Roofs(HashMap<IVec2, Vec<Roof>>);

fn cell(p: DVec2) -> IVec2 {
    (p / 4.0).floor().as_ivec2()
}

impl Roofs {
    pub fn load(sources: &Path) -> Result<Self> {
        let path = sources.join(FILE);
        let mut map: HashMap<IVec2, Vec<Roof>> = HashMap::new();
        if path.exists() {
            for r in pack::load_source::<Vec<Roof>>(&path)? {
                let c = DVec2::new(r.center[0].into(), r.center[1].into());
                map.entry(cell(c)).or_default().push(r);
            }
        }
        Ok(Self(map))
    }

    /// Roof measured at the middle of a footprint.
    pub fn at(&self, p: DVec2) -> Option<&Roof> {
        let c = cell(p);
        let near = (-1..=1).flat_map(|x| (-1..=1).map(move |y| c + IVec2::new(x, y)));
        near.filter_map(|c| self.0.get(&c))
            .flatten()
            .map(|r| {
                let q = DVec2::new(r.center[0].into(), r.center[1].into());
                (r, q.distance(p))
            })
            .filter(|(_, d)| *d < 1.5)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(r, _)| r)
    }
}

impl Roof {
    /// Shape of the roof over a building of a kind, where `guess` comes from
    /// the kind alone.
    pub fn shape(&self, kind: BuildingKind, guess: world::Roof) -> world::Roof {
        use BuildingKind::{Apartments, Civic, Garage, Hospital, Hotel, Office, Other, Retail};
        const PITCHED: f32 = 0.07;
        match kind {
            Garage if self.slope < 0.0 => world::Roof::Flat,
            Garage if self.slope > PITCHED => world::Roof::Gabled,
            Apartments | Civic | Hospital | Hotel | Office | Other | Retail => {
                if self.slope < PITCHED {
                    world::Roof::Flat
                } else if guess == world::Roof::Flat {
                    world::Roof::Gabled
                } else {
                    guess
                }
            }
            _ => guess,
        }
    }
}

/// Takes out the photos' green cast, which grows from white to dark.  Asphalt
/// at 5 places averages 115, 121, and 103.
fn neutral([r, g, b]: [f32; 3]) -> [f32; 3] {
    let k = ((235.0 - (r + g + b) / 3.0) / 122.0).clamp(0.0, 1.5);
    [r - 2.0 * k, g - 8.0 * k, b + 10.0 * k]
}

fn linear(v: f32) -> f32 {
    (v / 255.0).powf(2.2)
}

fn flat(ring: &[[f32; 2]]) -> Vec<DVec2> {
    let p = |p: &[f32; 2]| DVec2::new(p[0].into(), p[1].into());
    ring.iter().map(p).collect()
}

fn measure(b: &Building, sample: impl Fn(DVec2) -> Option<[f32; 4]>) -> Option<Sample> {
    let outer = flat(&b.footprint.outer);
    let holes: Vec<Vec<DVec2>> = b.footprint.holes.iter().map(|h| flat(h)).collect();
    let sides: Vec<(DVec2, DVec2)> = std::iter::once(&outer)
        .chain(&holes)
        .flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
        .collect();
    let (lo, hi) = geom::bounds(outer.iter().copied());
    let step = STEP.max(((hi - lo).element_product() / 4000.0).sqrt());
    let n = ((hi - lo) / step).ceil().as_ivec2();
    // Color, and the way the roof would face if it sloped.
    let mut found: Vec<([f32; 3], DVec2)> = Vec::new();
    let mut green = 0;
    for y in 0..n.y {
        for x in 0..n.x {
            let p = lo + (DVec2::new(x.into(), y.into()) + 0.5) * step;
            if !geom::contains(&outer, p) || holes.iter().any(|h| geom::contains(h, p)) {
                continue;
            }
            let near = sides
                .iter()
                .map(|&(a, b)| {
                    let (d, t) = geom::seg_dist(p, a, b);
                    (d, a.lerp(b, t))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            if near.0 < 1.0 {
                continue;
            }
            let [r, g, b, ir] = sample(p)?;
            // Trees over the roof.
            if ir - r > 0.12 * (ir + r) && g > b {
                green += 1;
                continue;
            }
            found.push((neutral([r, g, b]).map(linear), (near.1 - p) / near.0));
        }
    }
    if found.len() < 8 || green > 3 * found.len() {
        return None;
    }
    let light = |c: &[f32; 3]| c[0] * 0.3 + c[1] * 0.6 + c[2] * 0.1;
    found.sort_by(|a, b| light(&a.0).total_cmp(&light(&b.0)));
    // Shadows, vents, and skylights sit at the ends.
    let trim = found.len() / 8;
    let kept = &found[trim..found.len() - trim];
    let k = kept.len() as f32;
    let mean: [f32; 3] = std::array::from_fn(|i| kept.iter().map(|(c, _)| c[i]).sum::<f32>() / k);
    Some(Sample {
        center: geom::centroid(&outer),
        home: matches!(b.kind, BuildingKind::House | BuildingKind::Garage),
        color: mean.map(|v| ((v * WHITE).powf(1.0 / 2.2) * 255.0).round() as u8),
        slope: slope(kept, light(&mean)),
    })
}

/// Fits brightness to the way each place would face.
fn slope(kept: &[([f32; 3], DVec2)], mean: f32) -> DVec2 {
    let n = kept.len() as f64;
    let m = kept.iter().map(|k| k.1).sum::<DVec2>() / n;
    let (mut xx, mut xy, mut yy, mut b) = (0.0, 0.0, 0.0, DVec2::ZERO);
    for (c, d) in kept {
        let q = *d - m;
        let v = f64::from((c[0] * 0.3 + c[1] * 0.6 + c[2] * 0.1) / mean - 1.0);
        xx += q.x * q.x;
        xy += q.x * q.y;
        yy += q.y * q.y;
        b += q * v;
    }
    // Keeps rows of parallel faces from blowing up across the ridge.
    xx += 0.05 * n;
    yy += 0.05 * n;
    let det = xx * yy - xy * xy;
    DVec2::new(yy * b.x - xy * b.y, xx * b.y - xy * b.x) / det
}

pub fn run(data: &Path) -> Result<()> {
    let net: Network = pack::load(&data.join("pack/network.bin"))?;
    let mut tiles = HashSet::new();
    for p in net.shapes.iter().flat_map(|s| &s.path) {
        let p = DVec2::new(p[0].into(), p[1].into());
        for d in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            tiles.insert(TileId::containing(p + DVec2::from(d) * VIEW));
        }
        tiles.insert(TileId::containing(p));
    }
    // Neighbors share a photo.
    let mut groups: BTreeMap<(i32, i32), Vec<TileId>> = BTreeMap::new();
    for id in tiles {
        if pack::tile_path(data, id).exists() {
            let key = (id.x.div_euclid(SIDE), id.y.div_euclid(SIDE));
            groups.entry(key).or_default().push(id);
        }
    }
    let groups: Vec<_> = groups.into_iter().collect();
    let measure_group = |(key, ids): &((i32, i32), Vec<TileId>)| -> Result<Vec<Sample>> {
        let mut list = Vec::new();
        for &id in ids {
            let t: Tile = pack::load(&pack::tile_path(data, id))?;
            list.extend(t.buildings.into_iter().filter(|b| {
                b.min_height == 0.0 && !matches!(b.kind, BuildingKind::Shelter | BuildingKind::Tank)
            }));
        }
        if list.is_empty() {
            return Ok(vec![]);
        }
        let side = f64::from(SIDE) * TILE_SIZE;
        let lo = DVec2::new(key.0.into(), key.1.into()) * side - 60.0;
        let photo = Source::Naip.read(data, &[lo, lo + side + 120.0], STEP)?;
        let sample = |p| photo.sample(photo.pixel(p));
        Ok(list.iter().filter_map(|b| measure(b, sample)).collect())
    };
    let mut samples: Vec<Sample> = Vec::new();
    // Batches bound how many photos are open, since threads which wait for a
    // download take up more groups.
    for (i, some) in groups.chunks(32).enumerate() {
        info!("measuring roofs: {} of {} areas", i * 32, groups.len());
        let found: Vec<Vec<Sample>> = some.par_iter().map(measure_group).collect::<Result<_>>()?;
        samples.extend(found.into_iter().flatten());
    }
    // Homes have pitched roofs, whose bright sides face the sun.  Photos of
    // different hours meet along flight lines.
    let block = |p: DVec2| (p / 1500.0).floor().as_ivec2();
    let mut suns: HashMap<IVec2, DVec2> = HashMap::new();
    for s in samples.iter().filter(|s| s.home) {
        for d in (-1..=1).flat_map(|x| (-1..=1).map(move |y| IVec2::new(x, y))) {
            *suns.entry(block(s.center) + d).or_default() += s.slope;
        }
    }
    let roofs: Vec<Roof> = samples
        .into_iter()
        .map(|s| {
            let sun = suns.get(&block(s.center)).copied().unwrap_or_default();
            Roof {
                center: s.center.as_vec2().to_array(),
                color: s.color,
                slope: s.slope.dot(sun.normalize_or(DVec2::new(0.5, -0.86))) as f32,
            }
        })
        .collect();
    info!("{} roofs", roofs.len());
    pack::save_source(&data.join("sources").join(FILE), &roofs)
}
