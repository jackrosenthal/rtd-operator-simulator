//! Height of the finished ground at any point, blended from road profiles,
//! tracks, and terrain.

use glam::DVec2;

use rtd_core::curbs::Curb;

use super::creek::Creek;
use super::junction::{Ramp, lowered};
use super::plan::{Contour, Lookup, Region, unsnap};
use super::relief::Relief;
use super::ribbon::{Cap, Ribbon, smooth};

pub const CURB: f64 = 0.15;
/// Horizontal width of the curb's face.
pub const FACE: f64 = 0.03;
/// Back of the curb, from the face of the pavement.
pub const CURB_BACK: f64 = 0.18;
/// Ballast lies this far below the top of rail.
pub const BALLAST: f64 = 0.20;
pub const BALLAST_HALF: f64 = 1.9;
pub const CROWN: f64 = 0.02;
/// Beyond the pavement, ground stays level with the road, then meets the
/// terrain.  Meters for roads without curbs, and with curbs.
const LEVEL: (f64, f64) = (1.6, 3.6);
const BLEND: (f64, f64) = (4.6, 6.5);
const REACH: f64 = LEVEL.1 + BLEND.1 + 2.0;
/// The same for roads without curbs where a survey shows the shoulder.
const SURVEYED: (f64, f64) = (1.2, 2.4);

/// Meters from a deck within which other roads lose their pull on the height.
const PIN: f64 = 24.0;
/// Meters from a deck within which the road's height is the deck's.
const MOUTH: f64 = 8.0;

const CELL: f64 = 8.0;
const LOW: f64 = -64.0;
const CELLS: usize = 80;

pub struct Track {
    pub p: Vec<DVec2>,
    pub z: Vec<f64>,
    pub in_street: bool,
    /// Stretches paved for a crossing, in meters along the track.
    pub panels: Vec<(f64, f64)>,
}

/// Meters over which the ballast falls away from the end of a panel.
pub const PANEL_END: f64 = 0.6;

impl Track {
    /// Paving at fraction `t` of the segment that ends at point `i`.
    fn panel(&self, i: usize, t: f64) -> f64 {
        if self.panels.is_empty() {
            return 0.0;
        }
        let len = |w: &[DVec2]| w[0].distance(w[1]);
        let s = self.p[..i].windows(2).map(len).sum::<f64>() + len(&self.p[i - 1..=i]) * t;
        let past = |&(a, b): &(f64, f64)| (a - s).max(s - b).max(0.0);
        let near = self.panels.iter().map(past).fold(f64::MAX, f64::min);
        smooth(1.0 - near / PANEL_END)
    }
}

/// Paved width beside the middle of a track in a street.
pub const TRACKWAY: f64 = 1.9;

/// The closest track.
#[derive(Clone, Copy, Debug)]
pub struct Rail {
    pub distance: f64,
    /// Top of the rails.
    pub z: f64,
    pub in_street: bool,
    /// From 0 in ballast to 1 on the paving of a crossing.
    pub panel: f64,
}

/// Where a point lies relative to the nearest roads and tracks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    /// Road plane, extended past the pavement.
    pub road: f64,
    /// 1 beside the road, falling to 0 where the terrain takes over.
    pub near: f64,
    /// Meters beyond the closest street's pavement; negative inside.
    pub street: f64,
    pub minor: f64,
    /// Share of a full curb.
    pub curb: f64,
    /// The road runs in a cut with walls.
    pub trench: bool,
    /// The pavement continues past an end as a bridge or into a tunnel.
    pub cap: Option<(Cap, f64)>,
    /// Closest edge that contains the point, else the closest one.
    pub edge: Option<u32>,
    /// Between opposing one-way roads this many meters apart.
    pub median: Option<f64>,
    pub rail: Option<Rail>,
}

#[derive(Clone, Copy)]
struct Hit {
    ribbon: u32,
    /// Meters beyond the pavement.
    m: f64,
    z: f64,
    toward: DVec2,
    trench: bool,
    over: f64,
    cap: Cap,
    /// Up to 1 at an end that meets a deck.
    pin: f64,
    /// Up to 1 within a few meters of that end.
    mouth: f64,
    /// From 0 at the pavement's edge to 1 at the centerline.
    inner: f64,
}

/// Pavement of bus loops, which reaches far from the lanes.
pub struct Apron {
    inside: Lookup,
    edges: Vec<[DVec2; 2]>,
}

impl Apron {
    pub fn new(r: &Region) -> Self {
        let ring = |c: &Contour| {
            let p: Vec<DVec2> = c.iter().map(|&p| unsnap(p)).collect();
            (0..p.len())
                .map(|i| [p[i], p[(i + 1) % p.len()]])
                .collect::<Vec<_>>()
        };
        Self {
            inside: Lookup::new(r),
            edges: r.contours.iter().flat_map(ring).collect(),
        }
    }

    /// Meters to the edge, negative inside, up to `REACH`.
    fn distance(&self, p: DVec2) -> Option<f64> {
        let near = self
            .edges
            .iter()
            .filter(|[a, b]| p.cmpge(a.min(*b) - REACH).all() && p.cmple(a.max(*b) + REACH).all())
            .map(|[a, b]| {
                let d = *b - *a;
                let t = ((p - *a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                p.distance(*a + d * t)
            })
            .fold(REACH, f64::min);
        if self.inside.contains(p) {
            Some(-near)
        } else {
            (near < REACH).then_some(near)
        }
    }
}

pub struct Field<'a> {
    pub ribbons: &'a [Ribbon],
    pub tracks: &'a [Track],
    pub ramps: Vec<Ramp>,
    pub terrain: Option<&'a [f32]>,
    /// Finer heights, in place of the terrain's.
    pub relief: Option<&'a Relief>,
    creeks: &'a [Creek],
    apron: Apron,
    curbs: &'a [Curb],
    cells: Vec<Vec<(u32, u32)>>,
    rail_cells: Vec<Vec<(u32, u32)>>,
    ramp_cells: Vec<Vec<u32>>,
}

fn cell(v: f64) -> usize {
    (((v - LOW) / CELL).max(0.0) as usize).min(CELLS - 1)
}

fn index(p: DVec2) -> usize {
    cell(p.y) * CELLS + cell(p.x)
}

fn fill<T: Copy>(cells: &mut [Vec<T>], a: DVec2, b: DVec2, r: f64, item: T) {
    let (lo, hi) = (a.min(b) - r, a.max(b) + r);
    let top = LOW + CELL * CELLS as f64;
    if hi.x < LOW || hi.y < LOW || lo.x > top || lo.y > top {
        return;
    }
    for y in cell(lo.y)..=cell(hi.y) {
        for x in cell(lo.x)..=cell(hi.x) {
            let c = LOW + (DVec2::new(x as f64, y as f64) + 0.5) * CELL;
            let d = b - a;
            let t = (c - a).dot(d) / d.length_squared().max(1e-9);
            if c.distance(a + d * t.clamp(0.0, 1.0)) < r + CELL * 0.71 {
                cells[y * CELLS + x].push(item);
            }
        }
    }
}

/// Terrain before roads and streams.
pub fn elevation(t: &[f32], p: DVec2) -> f64 {
    use rtd_core::geo::TILE_SIZE;
    use rtd_core::world::TERRAIN_CELLS;
    let q = (p / (TILE_SIZE / TERRAIN_CELLS as f64))
        .clamp(DVec2::ZERO, DVec2::splat(TERRAIN_CELLS as f64 - 1e-6));
    let (i, j) = (q.x as usize, q.y as usize);
    let f = q.fract();
    let at = |i: usize, j: usize| t[j * (TERRAIN_CELLS + 1) + i] as f64;
    let low = at(i, j) + (at(i + 1, j) - at(i, j)) * f.x;
    let high = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * f.x;
    low + (high - low) * f.y
}

impl<'a> Field<'a> {
    pub fn new(
        ribbons: &'a [Ribbon],
        tracks: &'a [Track],
        ramps: Vec<Ramp>,
        terrain: Option<&'a [f32]>,
        creeks: &'a [Creek],
        apron: Apron,
        curbs: &'a [Curb],
    ) -> Self {
        let mut cells = vec![Vec::new(); CELLS * CELLS];
        for (r, b) in ribbons.iter().enumerate() {
            for i in 1..b.p.len() {
                let reach = REACH + b.half[i].max(b.half[i - 1]);
                fill(&mut cells, b.p[i - 1], b.p[i], reach, (r as u32, i as u32));
            }
        }
        let mut rail_cells = vec![Vec::new(); CELLS * CELLS];
        for (r, t) in tracks.iter().enumerate() {
            for i in 1..t.p.len() {
                fill(
                    &mut rail_cells,
                    t.p[i - 1],
                    t.p[i],
                    8.0,
                    (r as u32, i as u32),
                );
            }
        }
        let mut ramp_cells = vec![Vec::new(); CELLS * CELLS];
        for (i, r) in ramps.iter().enumerate() {
            fill(&mut ramp_cells, r.at, r.at, 3.0, i as u32);
        }
        Self {
            ribbons,
            tracks,
            ramps,
            terrain,
            relief: None,
            creeks,
            apron,
            curbs,
            cells,
            rail_cells,
            ramp_cells,
        }
    }

    pub fn terrain(&self, p: DVec2) -> f64 {
        let Some(t) = self.terrain else {
            return f64::NAN;
        };
        let z = self.relief.map_or_else(|| elevation(t, p), |r| r.at(p));
        self.creeks.iter().fold(z, |z, c| c.carve(p, z))
    }

    fn hits(&self, p: DVec2) -> ([Hit; 16], usize) {
        let none = Hit {
            ribbon: 0,
            m: f64::MAX,
            z: 0.0,
            toward: DVec2::ZERO,
            trench: false,
            over: 0.0,
            cap: Cap::Open,
            pin: 0.0,
            mouth: 0.0,
            inner: 0.0,
        };
        let (mut out, mut n) = ([none; 16], 0);
        let list = &self.cells[index(p)];
        let mut k = 0;
        while k < list.len() {
            let r = list[k].0;
            let b = &self.ribbons[r as usize];
            let mut best = (f64::MAX, 0usize, 0.0);
            while k < list.len() && list[k].0 == r {
                let i = list[k].1 as usize;
                let (a, d) = (b.p[i - 1], b.p[i] - b.p[i - 1]);
                let t = (p - a).dot(d) / d.length_squared().max(1e-9);
                let q = a + d * t.clamp(0.0, 1.0);
                let d2 = p.distance_squared(q);
                if d2 < best.0 {
                    best = (d2, i, t);
                }
                k += 1;
            }
            let (_, i, t) = best;
            let (a, d) = (b.p[i - 1], b.p[i] - b.p[i - 1]);
            let len = d.length().max(1e-6);
            let c = t.clamp(0.0, 1.0);
            let half = b.half[i - 1] + (b.half[i] - b.half[i - 1]) * c;
            let last = b.p.len() - 1;
            let (over, cap) = if t < 0.0 && i == 1 {
                (-t * len, b.caps[0])
            } else if t > 1.0 && i == last {
                ((t - 1.0) * len, b.caps[1])
            } else {
                (0.0, Cap::Open)
            };
            let q = a + d * c;
            // Past an end, measure sideways from the extended line.
            let side = d.perp_dot(p - a) / len;
            let lateral = if over > 0.0 {
                side.abs()
            } else {
                p.distance(q)
            };
            let m = if over > 0.0 {
                (lateral - half).max(over)
            } else {
                lateral - half
            };
            if m > REACH {
                continue;
            }
            let x = if over > 0.0 {
                side
            } else {
                lateral.copysign(side)
            };
            let crown = if b.minor {
                0.5 * CROWN * x.abs().min(half)
            } else if b.planar {
                0.75 * CROWN * (half - x.clamp(-half, half))
            } else {
                CROWN * x.abs().min(half)
            };
            // Pavement that laps under a deck stays out of sight.
            let crown = match cap {
                Cap::Open => crown,
                _ => crown + 0.008 * (over / 0.05).min(1.0),
            };
            let bank = b.bank[i - 1] + (b.bank[i] - b.bank[i - 1]) * c;
            // Banking replaces the crown as the slope grows.
            let flat = (bank.abs() / CROWN).min(1.0);
            let drop = crown * (1.0 - flat) - bank * x.clamp(-half - 1.5, half + 1.5);
            if n == out.len() {
                break;
            }
            let along = b.s[i - 1] + (b.s[i] - b.s[i - 1]) * c;
            let left = [along, b.s[b.s.len() - 1] - along];
            let past = (0..2)
                .filter(|&k| b.mouths[k] && !b.minor)
                .map(|k| left[k] + over)
                .fold(f64::MAX, f64::min);
            let pin = smooth(1.0 - past / PIN) * smooth(1.0 - m.max(0.0));
            out[n] = Hit {
                ribbon: r,
                m,
                z: b.z[i - 1] + (b.z[i] - b.z[i - 1]) * c - drop,
                toward: q - p,
                trench: b.trench[i - 1] || b.trench[i],
                over,
                cap,
                pin,
                mouth: smooth(1.0 - past / MOUTH),
                inner: (1.0 - lateral / half).clamp(0.0, 1.0),
            };
            n += 1;
        }
        (out, n)
    }

    /// Blends the heights of parallel tracks.
    fn rail(&self, p: DVec2) -> Option<Rail> {
        let list = &self.rail_cells[index(p)];
        let (mut near, mut sum, mut total) = ((f64::MAX, false, 0.0), 0.0, 0.0);
        let mut k = 0;
        while k < list.len() {
            let r = list[k].0;
            let b = &self.tracks[r as usize];
            let mut best = (f64::MAX, 0.0, 0, 0.0);
            while k < list.len() && list[k].0 == r {
                let i = list[k].1 as usize;
                let d = b.p[i] - b.p[i - 1];
                let t = (p - b.p[i - 1]).dot(d) / d.length_squared().max(1e-9);
                let c = t.clamp(0.0, 1.0);
                let dist = p.distance(b.p[i - 1] + d * c);
                if dist < best.0 {
                    best = (dist, b.z[i - 1] + (b.z[i] - b.z[i - 1]) * c, i, c);
                }
                k += 1;
            }
            if best.0 < 8.0 {
                let w = 1.0 / (0.05 + (best.0 - 0.8).max(0.0)).powi(3);
                sum += best.1 * w;
                total += w;
                if best.0 < near.0 {
                    near = (best.0, b.in_street, b.panel(best.2, best.3));
                }
            }
        }
        (total > 0.0).then(|| Rail {
            distance: near.0,
            z: sum / total,
            in_street: near.1,
            panel: near.2,
        })
    }

    pub fn sample(&self, p: DVec2) -> Sample {
        let (mut hits, n) = self.hits(p);
        let hits = &mut hits[..n];
        hits.sort_by_key(|h| self.ribbons[h.ribbon as usize].rank);
        let mut s = Sample {
            street: f64::MAX,
            minor: f64::MAX,
            rail: self.rail(p),
            ..Default::default()
        };
        let (mut sum, mut total, mut curb, mut trench) = (0.0, 0.0, 0.0, 0.0);
        let (mut free, mut best) = (1.0, f64::MAX);
        let (mut pinned, mut pins, mut pin) = (0.0, 0.0, 0.0f64);
        let mut k = 0;
        while k < n {
            let rank = self.ribbons[hits[k].ribbon as usize].rank;
            let mut covered: f64 = 0.0;
            while k < n && self.ribbons[hits[k].ribbon as usize].rank == rank {
                let h = hits[k];
                let b = &self.ribbons[h.ribbon as usize];
                let g = (1.0 - h.m.max(0.0) / REACH).max(0.0).powi(2);
                let w = free * g * (0.15 + (-h.m).clamp(0.0, 4.0)) + 1e-9;
                sum += h.z * w;
                total += w;
                // The road that holds the point wins, and more so at a mouth.
                let k2 = h.pin
                    * (0.001 + h.inner.powi(3))
                    * (-12.0 * h.m.max(0.0)).exp()
                    * (1.0 + 300.0 * h.mouth);
                pinned += h.z * k2;
                pins += k2;
                pin = pin.max(h.pin);
                curb += if b.curbed { w } else { 0.0 };
                trench += if h.trench { w } else { 0.0 };
                covered = covered.max(smooth(1.0 - h.m / 6.0));
                if b.minor {
                    s.minor = s.minor.min(h.m);
                } else {
                    s.street = s.street.min(h.m);
                }
                // The most important road that holds the point, else the
                // closest one.
                if h.m < best - 1e-3 && best > 0.0 {
                    best = h.m;
                    s.edge = Some(b.edge);
                    s.cap = (h.over > 0.0 && h.cap != Cap::Open).then_some((h.cap, h.over));
                }
                k += 1;
            }
            free *= 1.0 - covered;
        }
        if total > 0.0 {
            s.road = sum / total;
            if pins > 0.0 {
                s.road += (pinned / pins - s.road) * pin;
            }
            s.curb = curb / total;
            s.trench = trench / total > 0.5;
            let m = s.street.min(s.minor);
            let pick = |(open, curb): (f64, f64)| open + (curb - open) * s.curb;
            let (level, blend) = match self.relief {
                Some(_) => ((SURVEYED.0, LEVEL.1), (SURVEYED.1, BLEND.1)),
                None => (LEVEL, BLEND),
            };
            s.near = smooth(1.0 - (m - pick(level)) / pick(blend));
            if let Some(m) = self.curbs.iter().find_map(|c| c.beyond(p)) {
                (s.street, s.near) = (m, 1.0);
            }
        }
        if let Some(m) = self.apron.distance(p)
            && !s.trench
        {
            // Far from the lanes, the apron lies on the terrain.
            let terrain = self.terrain(p);
            let lane = s.street.min(s.minor);
            let k = if total > 0.0 {
                smooth(1.0 - (lane - 2.0) / (REACH - 4.0))
            } else {
                0.0
            };
            if !terrain.is_nan() {
                s.road = terrain + (s.road - terrain) * k;
            }
            let open = n > 0
                && hits[..n].iter().any(|h| {
                    let r = &self.ribbons[h.ribbon as usize];
                    !r.minor && !r.curbed && h.m < 6.0
                });
            if !open {
                s.curb = s.curb.max(smooth(1.0 - (m - LEVEL.1) / BLEND.1));
            }
            s.street = s.street.min(m);
            s.near = s.near.max(smooth(1.0 - (m - LEVEL.1) / BLEND.1));
        }
        if s.street > 0.0 && s.street < 12.0 {
            for i in 0..n {
                for j in i + 1..n {
                    let (a, b) = (&hits[i], &hits[j]);
                    let (ra, rb) = (
                        &self.ribbons[a.ribbon as usize],
                        &self.ribbons[b.ribbon as usize],
                    );
                    let gap = a.m + b.m;
                    let across = a
                        .toward
                        .normalize_or_zero()
                        .dot(b.toward.normalize_or_zero());
                    if ra.one_way
                        && rb.one_way
                        && !ra.minor
                        && !rb.minor
                        && gap < 14.0
                        && a.over == 0.0
                        && b.over == 0.0
                        && across < -0.75
                    {
                        s.median = Some(s.median.map_or(gap, |g: f64| g.min(gap)));
                    }
                }
            }
        }
        // Pavement flattens through a track.  Decks for trains alone lie below
        // the ties.
        if let Some(r) = s.rail {
            if total > 0.0 {
                // Track beside a bridge's end lies far below the road.
                let level = smooth((3.0 - (r.z - s.road).abs()) / 1.5);
                let k = smooth(1.0 - (r.distance - 1.7) / 3.5) * level;
                s.road += (r.z - s.road) * k;
            } else if r.in_street {
                s.road = r.z;
                s.curb = 1.0;
            } else {
                s.road = r.z - BALLAST - 0.04;
            }
            if r.in_street {
                let m = r.distance - TRACKWAY;
                s.street = s.street.min(m);
                s.near = s.near.max(smooth(1.0 - (m - LEVEL.1) / BLEND.1));
            }
        }
        s
    }

    /// Finished height off the pavement.
    pub fn beside(&self, p: DVec2, s: &Sample) -> f64 {
        let terrain = self.terrain(p);
        let mut z = terrain;
        if s.near > 0.0 {
            if s.trench && !terrain.is_nan() {
                return terrain.max(s.road);
            }
            let mut top = s.road + self.curb(p, s);
            if s.curb > 0.0 {
                top += CROWN * s.street.clamp(0.0, 3.0) * s.curb;
            }
            if let Some((cap, over)) = s.cap {
                match cap {
                    // Ground falls away below the deck.
                    Cap::Bridge => {
                        top = s.road - 0.25 - 0.12 * over;
                        if !terrain.is_nan() {
                            top = top.min(terrain.max(s.road - 1.0));
                        }
                    }
                    Cap::Tunnel if !terrain.is_nan() => return terrain,
                    _ => {}
                }
            }
            z = if terrain.is_nan() {
                top
            } else {
                terrain + (top - terrain) * s.near
            };
        }
        if let Some(r) = s.rail
            && !r.in_street
            && s.street > 0.3
            && s.minor > 0.3
        {
            let d = r.distance;
            let sunk = BALLAST + 0.38 * smooth((d - BALLAST_HALF) / 0.75);
            let bed = r.z - sunk * (1.0 - r.panel);
            let w = smooth(1.0 - (d - BALLAST_HALF - 0.75) / 4.0);
            z = if z.is_nan() { bed } else { z + (bed - z) * w };
        }
        z
    }

    /// Curb height left after driveways and ramps.
    pub fn curb(&self, p: DVec2, s: &Sample) -> f64 {
        if s.curb <= 0.0 {
            return 0.0;
        }
        let flat = s.rail.map_or(0.0, |r| {
            r.panel * smooth(1.0 - (r.distance - BALLAST_HALF) / 1.2)
        });
        let mut h = CURB * s.curb * (1.0 - flat);
        // Aprons climb from the gutter, then carry on as the driveway.
        let drive = lowered(s.minor.max(0.0));
        if drive > 0.0 {
            let climb = 0.09 * smooth(s.street / 1.6) * (1.0 - smooth((s.street - 3.0) / 4.0));
            h += ((0.02 + climb) * (1.0 - flat) - h) * drive;
        }
        for &r in &self.ramp_cells[index(p)] {
            h = h.min(CURB * s.curb * self.ramps[r as usize].height(p));
        }
        h
    }
}
