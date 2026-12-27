//! Floors of path tunnels, from a survey of the land every meter.  The coarser
//! terrain shows neither the paths which lead down to a tunnel nor the street
//! above.

use std::collections::HashMap;

use glam::DVec2;

use crate::geom;
use crate::lidar::Roadbeds;
use crate::vertical::Line;

/// Meters from a mouth to where the survey shows the floor, without the wall
/// above the opening.
const CLEAR: f64 = 3.0;
/// Meters along the paths from a mouth which the survey sets.
const FAR: f64 = 45.0;
/// Least depth of a floor below the street, in meters.  Tunnels built after the
/// survey show less.
const DEPTH: f64 = 2.2;
/// Depth below the street which a tunnel gets that the survey does not show yet.
/// Assumed, from those around, most of which lie 3 to 3.6 m deep.
const USUAL: f64 = 3.3;
/// Rise for each meter of the way up from there, also assumed.
const RAMP: f64 = 0.08;

fn tunnel(l: &Line) -> bool {
    l.walk && l.tunnel
}

fn open(l: &Line) -> bool {
    l.walk && !l.tunnel && !l.bridge
}

/// Meters around a mouth within which the survey sets the height of streets, and
/// those over which the terrain takes over.
const STREETS: (f64, f64) = (40.0, 20.0);

/// Meters from the middle of a tunnel within which the survey may show the floor
/// instead of the street above.
const HOLE: f64 = 9.0;

/// Tunnels for paths with a floor below the street.
#[derive(Default)]
pub struct Surveyed {
    pub mouths: Vec<DVec2>,
    tunnels: Vec<Vec<DVec2>>,
}

impl Surveyed {
    /// Height of the land at `p`, given those of the terrain and the survey.  The
    /// coarser terrain blends the cuts with the streets beside.  Not a number
    /// where neither shows the street.
    pub fn land(&self, p: DVec2, terrain: f64, survey: Option<f64>) -> f64 {
        let away = self.mouths.iter().map(|m| m.distance(p));
        let away = away.fold(f64::MAX, f64::min);
        let share = ((STREETS.0 + STREETS.1 - away) / STREETS.1).clamp(0.0, 1.0);
        if share == 0.0 {
            return terrain;
        }
        let mut pieces = self.tunnels.iter().flat_map(|t| t.windows(2));
        if pieces.any(|w| geom::seg_dist(p, w[0], w[1]).0 < HOLE) {
            return f64::NAN;
        }
        // The survey leaves out bridges.
        let street = survey.filter(|z| *z > terrain - 1.0);
        street.map_or(terrain, |z| terrain + (z - terrain) * share)
    }
}

/// Points which show the tiles that [`survey`] and [`Surveyed::land`] need.
pub fn places<'a>(lines: &'a [Line], far: &'a [f64]) -> impl Iterator<Item = DVec2> + 'a {
    let near = move |l: &&Line| {
        let ends = [l.from, l.to].map(|n| far.get(n as usize).is_some_and(|f| f.is_finite()));
        l.walk && ends.contains(&true)
    };
    let around = |p: DVec2| {
        let reach = STREETS.0 + STREETS.1;
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|d| p + DVec2::from(d) * reach)
    };
    lines.iter().filter(near).flat_map(move |l| {
        let on = l.pts.windows(2).flat_map(|w| {
            let n = (w[0].distance(w[1]) / 8.0).ceil() as usize;
            (0..=n).map(move |i| w[0].lerp(w[1], i as f64 / n.max(1) as f64))
        });
        let ends = [l.pts[0], l.pts[l.pts.len() - 1]];
        on.chain(ends.into_iter().flat_map(around))
            .collect::<Vec<_>>()
    })
}

/// Meters along the lines `at` nodes from one node, by node.
fn through(
    lines: &[Line],
    at: &HashMap<u32, Vec<usize>>,
    from: u32,
    most: f64,
) -> HashMap<u32, f64> {
    let mut out = HashMap::from([(from, 0.0)]);
    let mut queue = vec![from];
    while let Some(n) = queue.pop() {
        for &i in at.get(&n).into_iter().flatten() {
            let l = &lines[i];
            let next = if l.from == n { l.to } else { l.from };
            let far = out[&n] + geom::length(&l.pts);
            if far < most && out.get(&next).is_none_or(|d| far < *d) {
                out.insert(next, far);
                queue.push(next);
            }
        }
    }
    out
}

/// Height of the street above a tunnel, beside the part which the survey may
/// leave open.
fn street(l: &Line, beds: &Roadbeds) -> Option<f64> {
    let cum = geom::cumulative(&l.pts);
    let mut z: Vec<f64> = [0.35, 0.5, 0.65]
        .into_iter()
        .flat_map(|t| {
            let (p, along) = geom::point_at(&l.pts, &cum, t * cum[cum.len() - 1]);
            [-14.0, -10.0, 10.0, 14.0].map(|d| p + along.perp() * d)
        })
        .filter_map(|p| beds.at(p))
        .collect();
    z.sort_by(f64::total_cmp);
    z.get(z.len() / 2).copied()
}

/// Floors by node of the tunnels below a street which are newer than the survey.
fn newer(
    lines: &[Line],
    light: &HashMap<u32, Vec<usize>>,
    known: &HashMap<u32, f64>,
    beds: &Roadbeds,
) -> HashMap<u32, f64> {
    let bounds = |l: &Line| {
        let (low, high) = (DVec2::MAX, DVec2::MIN);
        l.pts
            .iter()
            .fold((low, high), |(a, b), p| (a.min(*p), b.max(*p)))
    };
    let crosses = |a: &[DVec2], b: &[DVec2]| {
        a.windows(2).any(|p| {
            b.windows(2).any(|q| {
                let (d, e) = (p[1] - p[0], q[1] - q[0]);
                d.perp_dot(q[0] - p[0]) * d.perp_dot(q[1] - p[0]) < 0.0
                    && e.perp_dot(p[0] - q[0]) * e.perp_dot(p[1] - q[0]) < 0.0
            })
        })
    };
    let streets = lines.iter();
    let streets: Vec<_> = streets
        .filter(|l| !l.walk && l.track.is_none() && !l.tunnel)
        .map(|l| (l, bounds(l)))
        .collect();
    let mut out: HashMap<u32, f64> = HashMap::new();
    for l in lines.iter().filter(|l| tunnel(l)) {
        let ends = [l.from, l.to];
        let outside = ends.iter().all(|n| light.contains_key(n));
        if !outside || ends.iter().any(|n| known.contains_key(n)) {
            continue;
        }
        let (low, high) = bounds(l);
        let above = streets.iter().filter(|(s, (a, b))| {
            a.cmple(high).all() && b.cmpge(low).all() && crosses(&l.pts, &s.pts)
        });
        let above: Vec<&Line> = above.map(|(s, _)| *s).collect();
        // Below a bridge, paths lie on the ground.
        if above.is_empty() || above.iter().any(|s| s.bridge) {
            continue;
        }
        let Some(floor) = street(l, beds).map(|z| z - USUAL) else {
            continue;
        };
        for n in ends {
            let z = out.entry(n).or_insert(floor);
            *z = floor.min(*z);
        }
    }
    out
}

/// Gives tunnels for paths, and the paths which lead there, their surveyed
/// heights.  `far` holds the meters from the closest mouth by node.
pub fn survey(
    lines: &mut [Line],
    far: &[f64],
    beds: &Roadbeds,
    stairs: impl Fn(&Line) -> bool,
) -> Surveyed {
    let far = |n: u32| far.get(n as usize).copied().unwrap_or(f64::INFINITY);
    let (mut dark, mut light): (HashMap<u32, Vec<usize>>, HashMap<u32, Vec<usize>>) =
        Default::default();
    for (i, l) in lines.iter().enumerate() {
        for n in [l.from, l.to] {
            if tunnel(l) {
                dark.entry(n).or_default().push(i);
            } else if open(l) && !stairs(l) {
                light.entry(n).or_default().push(i);
            }
        }
    }
    // Surveyed ones first, and then those with an assumed floor.
    let mut mouths: HashMap<u32, f64> = HashMap::new();
    for (&n, tunnels) in &dark {
        let outside = light.get(&n).into_iter().flatten().filter_map(|&i| {
            let l = &lines[i];
            let cum = geom::cumulative(&l.pts);
            let len = cum[cum.len() - 1];
            let s = CLEAR.min(len);
            let s = if l.from == n { s } else { len - s };
            beds.floor(geom::point_at(&l.pts, &cum, s).0)
        });
        let Some(floor) = outside.reduce(f64::min) else {
            continue;
        };
        let above = tunnels.iter().filter_map(|&i| street(&lines[i], beds));
        if above.reduce(f64::max).is_some_and(|z| z - floor > DEPTH) {
            mouths.insert(n, floor);
        }
    }
    let assumed = newer(lines, &light, &mouths, beds);
    let mut ramps: HashMap<u32, f64> = HashMap::new();
    for (&n, &floor) in &assumed {
        mouths.insert(n, floor);
        for (n, far) in through(lines, &light, n, FAR) {
            let z = floor + RAMP * far;
            let low = ramps.entry(n).or_insert(z);
            *low = low.min(z);
        }
    }
    let ways: Vec<(HashMap<u32, f64>, f64)> = {
        let mut known: Vec<_> = mouths.iter().map(|(n, z)| (*n, *z)).collect();
        known.sort_by_key(|k| k.0);
        let way = |(n, z)| (through(lines, &dark, n, f64::MAX), z);
        known.into_iter().map(way).collect()
    };
    // Even slopes from mouth to mouth.
    let inside = |n: u32| {
        let near = ways.iter().filter_map(|(d, z)| Some((*d.get(&n)?, z)));
        let (sum, total) = near.fold((0.0, 0.0), |(sum, total), (d, z)| {
            let w = 1.0 / d.max(1e-3);
            (sum + z * w, total + w)
        });
        (total > 0.0).then(|| sum / total)
    };
    let decks: Vec<Option<Vec<f64>>> = lines
        .iter()
        .map(|l| {
            let cum = geom::cumulative(&l.pts);
            let len = *cum.last()?;
            if tunnel(l) {
                let [a, b] = [inside(l.from)?, inside(l.to)?];
                return Some(
                    cum.iter()
                        .map(|s| a + (b - a) * s / len.max(1e-6))
                        .collect(),
                );
            }
            if !open(l) || stairs(l) {
                return None;
            }
            let ends = [l.from, l.to];
            let near = ends.map(|n| if mouths.contains_key(&n) { 0.0 } else { far(n) });
            if near.iter().all(|f| *f >= FAR) {
                return None;
            }
            let height = |(p, s): (&DVec2, &f64)| {
                for (n, d) in [(l.from, *s), (l.to, len - s)] {
                    if let Some(z) = mouths.get(&n).filter(|_| d < CLEAR) {
                        return *z;
                    }
                }
                let ramp = [(l.from, *s), (l.to, len - s)]
                    .into_iter()
                    .filter_map(|(n, d)| ramps.get(&n).map(|z| z + RAMP * d))
                    .reduce(f64::min);
                if let Some(ramp) = ramp {
                    return beds.at(*p).filter(|z| ramp < *z).map_or(f64::NAN, |_| ramp);
                }
                let far = (near[0] + s).min(near[1] + len - s);
                let z = (far < FAR).then(|| beds.floor(*p)).flatten();
                z.unwrap_or(f64::NAN)
            };
            Some(l.pts.iter().zip(&cum).map(height).collect())
        })
        .collect();
    for (l, deck) in lines.iter_mut().zip(decks) {
        if let Some(deck) = deck.filter(|_| l.deck.is_empty()) {
            l.deck = deck;
        }
    }
    let mut out = Surveyed::default();
    for l in lines.iter().filter(|l| tunnel(l) && !l.deck.is_empty()) {
        let ends = [(l.from, l.pts[0]), (l.to, l.pts[l.pts.len() - 1])];
        let found = ends.into_iter().filter(|e| mouths.contains_key(&e.0));
        out.mouths.extend(found.map(|e| e.1));
        out.tunnels.push(l.pts.clone());
    }
    out
}
