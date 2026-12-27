//! Height of the finished ground at any point, blended from road profiles,
//! tracks, and terrain.

use glam::DVec2;

use rtd_core::curbs::Curb;
use rtd_core::geo::TILE_SIZE;

use super::creek::Creek;
use super::cut::{Beside, Cut};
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
/// Meters of height between roads which start to part their pavements, and which
/// part them fully.
const APART: (f64, f64) = (1.0, 2.75);
/// Meters of height between them from which the edges get points.
const SEAM: f64 = 2.4;
/// The same between a road and land.
const BANK: f64 = 3.5;
/// Meters between the pavements of roads which touch.
const TOUCH: f64 = 1.0;
/// Meters past the pavement's edge where the height stops being the road's.
const EDGE: f64 = 0.5;
/// Meters that pavement may run past its end, around a bend at a deck.
const WEDGE: f64 = 2.0;

const CELL: f64 = 8.0;
const LOW: f64 = -64.0;
const CELLS: usize = 80;

/// Meters which pavement `half` wide on each side runs past an end that meets a
/// deck, to close the outside of a bend.  Takes the sine of the bend.
pub fn wedge(half: f64, bend: f64) -> f64 {
    0.15 + half * bend.min(0.3)
}

pub struct Track {
    pub p: Vec<DVec2>,
    pub z: Vec<f64>,
    pub in_street: bool,
    /// Stretches paved for a crossing, in meters along the track.
    pub panels: Vec<(f64, f64)>,
    /// Stretches where pavement beside the track ends at the ballast.
    pub clear: Vec<(f64, f64)>,
    /// Ends where the track goes on into a tunnel.
    pub mouths: [bool; 2],
}

/// Meters past the mouth of a tunnel over which the hill takes over from the
/// bed.
const HILL: f64 = 1.5;

/// Meters from the ballast to the top of the wall which holds the pavement
/// beside the track.
const WALL: f64 = 0.35;

/// Meters over which the ballast falls away from the end of a panel.
pub const PANEL_END: f64 = 0.6;

impl Track {
    /// From 1 on one of the `stretches` to 0 past its end, at fraction `t` of
    /// the segment that ends at point `i`.
    fn on(&self, stretches: &[(f64, f64)], i: usize, t: f64) -> f64 {
        if stretches.is_empty() {
            return 0.0;
        }
        let len = |w: &[DVec2]| w[0].distance(w[1]);
        let s = self.p[..i].windows(2).map(len).sum::<f64>() + len(&self.p[i - 1..=i]) * t;
        let past = |&(a, b): &(f64, f64)| (a - s).max(s - b).max(0.0);
        let near = stretches.iter().map(past).fold(f64::MAX, f64::min);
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
    /// Up to 1 where pavement beside the track ends at the ballast.
    pub clear: f64,
    /// 1 beside the bed, falling to 0 past the mouth of a tunnel.
    pub bed: f64,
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
    /// The same where the pavement laps past that end.
    lap: f64,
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

/// Level ground at a bus stop, where people wait and step into the bus.
struct Pad {
    sign: DVec2,
    /// The way that buses face.
    ahead: DVec2,
    /// Height of the road at the sign.
    z: f64,
}

impl Pad {
    /// Meters behind and ahead of the sign, and to each side.
    const LENGTH: (f64, f64) = (9.0, 2.0);
    const ASIDE: f64 = 1.8;
    const BLEND: f64 = 1.5;

    fn holds(&self, p: DVec2) -> f64 {
        let q = p - self.sign;
        let along = q.dot(self.ahead);
        let out = (along - Self::LENGTH.1).max(-Self::LENGTH.0 - along);
        let aside = q.perp_dot(self.ahead).abs() - Self::ASIDE;
        // Neighboring tiles do not know the stop.
        let inside = p.min(TILE_SIZE - p).min_element();
        smooth(1.0 - out / Self::BLEND)
            * smooth(1.0 - aside / Self::BLEND)
            * smooth(inside / Self::BLEND)
    }

    /// Points where the ground bends.
    fn points(&self) -> impl Iterator<Item = DVec2> {
        let left = self.ahead.perp();
        let along = [
            -Self::LENGTH.0 - Self::BLEND,
            -Self::LENGTH.0,
            -3.5,
            Self::LENGTH.1,
            Self::LENGTH.1 + Self::BLEND,
        ];
        let aside = [Self::ASIDE + Self::BLEND, Self::ASIDE, 0.0];
        let aside = aside.into_iter().flat_map(|a| [-a, a]);
        aside
            .flat_map(move |v| along.map(|u| self.sign + self.ahead * u + left * v))
            .filter(|p| p.cmpgt(DVec2::ZERO).all() && p.cmplt(DVec2::splat(TILE_SIZE)).all())
    }
}

/// A straight piece of a bridge.  Surveys leave parts of bridges in the land
/// below.
pub struct Span {
    pub ends: [DVec2; 2],
    pub z: [f64; 2],
    pub half: f64,
    /// Meters from each end of the piece to the closest end of the bridge.
    pub over: [f64; 2],
}

impl Span {
    /// Highest that land may lie below the deck at `p`.
    fn below(&self, p: DVec2) -> Option<f64> {
        /// Bends open a gap between two pieces.
        const GAP: f64 = 0.5;
        let [a, b] = self.ends;
        let d = b - a;
        let len = d.length().max(1e-6);
        let s = (p - a).dot(d) / len;
        let [low, high] = self.over.map(|o| if o > 0.0 { GAP } else { 0.0 });
        if s < -low || s > len + high || (d.perp_dot(p - a) / len).abs() > self.half {
            return None;
        }
        let t = (s / len).clamp(0.0, 1.0);
        let at = |[a, b]: [f64; 2]| a + (b - a) * t;
        let over = at(self.over);
        // A walk goes on from the very end.
        Some(at(self.z) - 0.02 - 0.23 * smooth(over / 0.5) - 0.12 * over.min(10.0))
    }
}

pub struct Field<'a> {
    pads: Vec<Pad>,
    pub ribbons: &'a [Ribbon],
    pub tracks: &'a [Track],
    pub ramps: Vec<Ramp>,
    pub terrain: Option<&'a [f32]>,
    /// Finer heights, in place of the terrain's.
    pub relief: Option<&'a Relief>,
    pub spans: Vec<Span>,
    pub cut: Option<&'a Cut>,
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
                if b.s[i - 1] >= b.reach[0] && b.len() - b.s[i] >= b.reach[1] {
                    continue;
                }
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
            pads: vec![],
            ribbons,
            tracks,
            ramps,
            terrain,
            relief: None,
            spans: Vec::new(),
            cut: None,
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

    /// Whether another road runs beside `p` on the edge of road `r`, whose
    /// direction there is `dir`.  Where the edges of two roads meet, only the
    /// first of the two answers yes.
    pub fn beside_road(&self, r: usize, p: DVec2, dir: DVec2) -> bool {
        const GAP: f64 = 3.0;
        const SAME: f64 = 0.25;
        let (hits, n) = self.hits(p);
        let beside = hits[..n].iter().filter(|h| {
            let along = h.toward.normalize_or_zero().dot(dir).abs() < 0.7;
            let other = h.ribbon as usize != r && !self.ribbons[h.ribbon as usize].minor;
            other && along && h.over <= 0.0 && h.m < GAP
        });
        let mut any = false;
        for h in beside {
            if h.m.abs() < SAME && (h.ribbon as usize) < r {
                return false;
            }
            any = true;
        }
        any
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
            lap: 0.0,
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
            // Slopes begin at the centerline, wherever the pavement ends.
            let aside = b.aside[i - 1] + (b.aside[i] - b.aside[i - 1]) * c;
            let (x, wide) = (x - aside, half + aside.abs());
            let crown = if b.minor {
                0.5 * CROWN * x.abs().min(wide)
            } else if b.planar {
                0.75 * CROWN * (wide - x.clamp(-wide, wide))
            } else {
                CROWN * x.abs().min(wide)
            };
            // Pavement that laps under a deck stays out of sight.
            let crown = match cap {
                Cap::Open => crown,
                _ => crown + 0.008 * (over / 0.05).min(1.0),
            };
            let bank = b.bank[i - 1] + (b.bank[i] - b.bank[i - 1]) * c;
            // Banking replaces the crown as the slope grows.
            let flat = (bank.abs() / CROWN).min(1.0);
            let drop = crown * (1.0 - flat) - bank * x.clamp(-wide - 1.5, wide + 1.5);
            if n == out.len() {
                break;
            }
            let along = b.s[i - 1] + (b.s[i] - b.s[i - 1]) * c;
            let left = [along, b.s[b.s.len() - 1] - along];
            let past = (0..2)
                .filter(|&k| b.mouths[k] && !b.minor)
                .map(|k| left[k] + over)
                .fold(f64::MAX, f64::min);
            let pin = |m: f64| smooth(1.0 - past / PIN) * smooth(1.0 - m.max(0.0));
            let beyond = (over - wedge(half, 1.0)).max(lateral - half);
            out[n] = Hit {
                ribbon: r,
                m,
                z: b.z[i - 1] + (b.z[i] - b.z[i - 1]) * c - drop,
                toward: q - p,
                trench: b.trench[i - 1] || b.trench[i],
                over,
                cap,
                pin: pin(m),
                lap: pin(beyond),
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
        let (mut near, mut sum, mut total) = ((f64::MAX, false, 0.0, 0.0, 1.0), 0.0, 0.0);
        let mut k = 0;
        while k < list.len() {
            let r = list[k].0;
            let b = &self.tracks[r as usize];
            let mut best = (f64::MAX, 0.0, 0, 0.0, 0.0);
            while k < list.len() && list[k].0 == r {
                let i = list[k].1 as usize;
                let d = b.p[i] - b.p[i - 1];
                let t = (p - b.p[i - 1]).dot(d) / d.length_squared().max(1e-9);
                let c = t.clamp(0.0, 1.0);
                let dist = p.distance(b.p[i - 1] + d * c);
                if dist < best.0 {
                    let past = match (t < 0.0 && i == 1, t > 1.0 && i + 1 == b.p.len()) {
                        (true, _) if b.mouths[0] => -t * d.length(),
                        (_, true) if b.mouths[1] => (t - 1.0) * d.length(),
                        _ => 0.0,
                    };
                    let z = b.z[i - 1] + (b.z[i] - b.z[i - 1]) * c;
                    best = (dist, z, i, c, past);
                }
                k += 1;
            }
            if best.0 < 8.0 {
                let w = 1.0 / (0.05 + (best.0 - 0.8).max(0.0)).powi(3);
                sum += best.1 * w;
                total += w;
                if best.0 < near.0 {
                    let on = |s: &[(f64, f64)]| b.on(s, best.2, best.3);
                    let bed = smooth(1.0 - best.4 / HILL);
                    near = (best.0, b.in_street, on(&b.panels), on(&b.clear), bed);
                }
            }
        }
        (total > 0.0).then(|| Rail {
            distance: near.0,
            z: sum / total,
            in_street: near.1,
            panel: near.2,
            clear: near.3,
            bed: near.4,
        })
    }

    /// The closest street whose height is about `z`.
    fn street(&self, p: DVec2, z: f64) -> Option<Hit> {
        let (hits, n) = self.hits(p);
        hits[..n]
            .iter()
            .filter(|h| !self.ribbons[h.ribbon as usize].minor && (h.z - z).abs() < 1.0)
            .min_by(|a, b| a.m.total_cmp(&b.m))
            .copied()
    }

    /// Levels the ground at a stop.
    pub fn add_pad(&mut self, sign: DVec2, ahead: DVec2, z: f64) {
        let near = self.street(sign, z).map_or(z, |h| h.z);
        self.pads.push(Pad {
            sign,
            ahead,
            z: near,
        });
    }

    /// Points where pads bend the ground.
    pub fn pad_points(&self) -> impl Iterator<Item = DVec2> {
        self.pads.iter().flat_map(Pad::points)
    }

    /// Lowest and highest road within `reach` meters, and how many there are.
    fn roads(&self, p: DVec2, reach: f64) -> (f64, f64, usize) {
        let (hits, n) = self.hits(p);
        let near = hits[..n].iter().filter(|h| h.m < reach);
        near.fold((f64::MAX, f64::MIN, 0), |r, h| {
            (r.0.min(h.z), r.1.max(h.z), r.2 + 1)
        })
    }

    /// Whether roads at different heights lie side by side here.
    pub fn roads_part(&self, p: DVec2) -> bool {
        let (low, high, _) = self.roads(p, 8.0);
        high - low > SEAM
    }

    /// Whether height `z` is that of the road here, with no other height near.
    pub fn undisturbed(&self, p: DVec2, z: f64) -> bool {
        let (low, high, _) = self.roads(p, 2.0);
        high - low < 0.5 && z > low - 0.1 && z < high + 0.1
    }

    /// Whether a road's edge here lies beside a road or land at another height.
    pub fn parts(&self, p: DVec2) -> bool {
        let (low, high, count) = self.roads(p, TOUCH);
        if count > 1 {
            return high - low > SEAM;
        }
        let ((low, high, _), land) = (self.roads(p, 8.0), self.terrain(p));
        high - low > SEAM || high.max(land) - low.min(land) > BANK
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
        let (mut free, mut best, mut link) = (1.0, f64::MAX, false);
        let (mut pinned, mut pins, mut pin) = (0.0, 0.0, 0.0f64);
        // Pavement at another height does not reach into a road beside, nor what
        // passes below into the end of a bridge.
        let mut shut = [0.0; 16];
        let above = |o: &Hit, h: &Hit| {
            let past = if o.inner > 0.0 {
                o.over.min(WEDGE)
            } else {
                0.0
            };
            // The edge of the road below gives way farther out at the very end.
            let end = smooth((o.mouth - 0.9) / 0.05) * smooth(2.0 + h.m / EDGE);
            let reach = EDGE * (1.5 + end);
            f64::from(o.z > h.z) * o.mouth * smooth((reach + past - o.m) / EDGE)
        };
        for (i, h) in hits.iter().enumerate() {
            let open = hits.iter().fold(1.0, |open, o| {
                let beside = f64::from(o.m < h.m && h.m > 0.0) * smooth(1.0 - o.m / EDGE);
                let apart = smooth(((o.z - h.z).abs() - APART.0) / (APART.1 - APART.0));
                open * (1.0 - apart * (beside * (1.0 - above(h, o))).max(above(o, h)))
            });
            shut[i] = 1.0 - open;
        }
        // A street above a tunnel's mouth keeps its height.
        let held = hits
            .iter()
            .any(|h| h.m <= 0.0 && !self.ribbons[h.ribbon as usize].minor);
        let mut k = 0;
        while k < n {
            let rank = self.ribbons[hits[k].ribbon as usize].rank;
            let mut covered: f64 = 0.0;
            while k < n && self.ribbons[hits[k].ribbon as usize].rank == rank {
                let h = hits[k];
                let b = &self.ribbons[h.ribbon as usize];
                let g = (1.0 - h.m.max(0.0) / REACH).max(0.0).powi(2);
                let open = 1.0 - shut[k];
                let w = free * open * g * (0.15 + (-h.m).clamp(0.0, 4.0)) + 1e-9;
                sum += h.z * w;
                total += w;
                let end = if held { h.pin } else { h.lap };
                // The road that holds the point wins, and more so at a mouth.
                let k2 = end
                    * (0.001 + h.inner.powi(3))
                    * (-12.0 * h.m.max(0.0)).exp()
                    * (1.0 + 300.0 * h.mouth)
                    * open;
                pinned += h.z * k2;
                pins += k2;
                pin = pin.max(end * open);
                curb += if b.curbed { w } else { 0.0 };
                trench += if h.trench { w } else { 0.0 };
                covered = covered.max(open * smooth(1.0 - h.m / 6.0));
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
                    link = b.link;
                } else if link && !b.link && !b.minor && h.m <= 0.0 && open > 0.5 {
                    // A turn lane or a ramp begins at the edge of the street's
                    // lanes.
                    s.edge = Some(b.edge);
                    link = false;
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
                let level = if r.in_street {
                    1.0
                } else {
                    smooth((3.0 - (r.z - s.road).abs()) / 1.5)
                };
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
        let whole = self.uncut(p, s);
        let Some(cut) = self.cut else { return whole };
        cut.carve(p, whole, |q| {
            let s = self.sample(q);
            Beside {
                z: self.uncut(q, &s),
                street: s.street,
                minor: s.minor,
                track: s.rail.map_or(f64::MAX, |r| r.distance),
            }
        })
    }

    /// Height before paths to tunnels cut the ground open.
    fn uncut(&self, p: DVec2, s: &Sample) -> f64 {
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
        for pad in &self.pads {
            let k = pad.holds(p);
            if k > 0.0
                && let Some(h) = self.street(p, pad.z)
            {
                // The deck of a bridge lies over this ground.
                let under = smooth(h.over / 0.5);
                let slope = CROWN * h.m.clamp(0.0, 3.0) * s.curb;
                let top = h.z + (self.curb(p, s) + slope) * (1.0 - under) - 0.1 * under;
                z = if z.is_nan() { top } else { z + (top - z) * k };
            }
        }
        z = self
            .spans
            .iter()
            .filter_map(|d| d.below(p))
            .fold(z, f64::min);
        let open = s.street > 0.3 && s.minor > 0.3;
        if let Some(r) = s.rail
            && !r.in_street
            && (open || r.clear > 0.0)
        {
            let d = r.distance;
            let sunk = BALLAST + 0.38 * smooth((d - BALLAST_HALF) / 0.75);
            let bed = r.z - sunk * (1.0 - r.panel);
            let w = if open {
                smooth(1.0 - (d - BALLAST_HALF - 0.75) / 4.0)
            } else {
                r.clear * smooth(1.0 - (d - BALLAST_HALF) / WALL)
            };
            let w = w * r.bed;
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
