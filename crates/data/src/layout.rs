//! Chooses the lanes that best explain the curbs and the paint of a street,
//! starting from the lanes that OpenStreetMap gives.

use std::cell::OnceCell;

use rtd_core::world::*;

use crate::imagery::arrows::Arrow;
use crate::imagery::stripes::Stripe;

/// Meters between places where a lane may end.
const GRID: f64 = 0.1;

/// What sets the usual lanes of a street.
#[derive(Clone, Copy)]
pub struct Street {
    pub class: RoadClass,
    /// Fast enough for shoulders instead of parking.
    pub fast: bool,
    /// Whether the other direction runs in the same pavement as a road on the
    /// left, often past a center turn lane that belongs to neither road.
    pub shared: bool,
    /// Whether anyone may leave a car, unlike on a ramp or in a roundabout.
    pub parks: bool,
    /// Whether the left and the right curb may get parking which the map lacks.
    pub adds: [bool; 2],
    /// Whether more cars park on the right than on the left, where someone counted.
    pub fuller: Option<bool>,
    /// Cost of parking on the map, left and right, where the map likely guesses.
    pub doubt: [f64; 2],
    /// Extra cost of parking which the map lacks, left and right.
    pub unseen: [f64; 2],
    /// Cost of a right-turn lane which the map lacks.
    pub turn_lane: f64,
    /// Whether the left curb is a median's.
    pub parted: bool,
    /// Whether a bike path runs along the curb, left and right.
    pub guarded: [bool; 2],
}

impl Street {
    pub fn of(a: &RoadEdge) -> Self {
        Self {
            class: a.class,
            fast: a.speed_limit > 17.0,
            shared: false,
            parks: !a.link,
            adds: [true; 2],
            fuller: None,
            doubt: [0.0; 2],
            unseen: [0.0; 2],
            turn_lane: 2.0,
            parted: false,
            guarded: [false; 2],
        }
    }

    /// Whether the parking on the map is a guess.
    fn guessed(self) -> bool {
        self.class == RoadClass::Residential
    }
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub lanes: Vec<Lane>,
    /// Lower is better.
    pub cost: f64,
    /// The part of the cost for changes to the map.
    pub edits: f64,
}

/// Paint seen on a street, in meters from the left curb.
#[derive(Clone, Copy)]
pub struct Marks<'a> {
    pub stripes: &'a [Stripe],
    pub arrows: &'a [Arrow],
    /// Left and right edge of a raised median.
    pub median: Option<(f64, f64)>,
}

/// What a street offers besides lanes for traffic, from the traffic outward.
/// A drive lane there is a right-turn lane, which only paint can show.
const SIDES: [&[LaneKind]; 9] = [
    &[],
    &[LaneKind::Parking],
    &[LaneKind::Bike],
    &[LaneKind::Shoulder],
    &[LaneKind::Bike, LaneKind::Parking],
    &[LaneKind::Drive],
    &[LaneKind::Bike, LaneKind::Drive],
    // Bikes behind a buffer, or behind parked cars.
    &[LaneKind::Shoulder, LaneKind::Bike],
    &[LaneKind::Parking, LaneKind::Shoulder, LaneKind::Bike],
];

/// Typical width, tolerance, and limits.
fn widths(k: LaneKind, curb: bool, class: RoadClass) -> (f64, f64, f64, f64) {
    use LaneKind::*;
    // The gutter belongs to the lane at the curb.
    let pan = if curb { 0.2 } else { 0.0 };
    match k {
        Drive | Bus | Express if class == RoadClass::Motorway => (3.65, 0.2, 3.2, 5.0),
        Drive | Bus | Express if class >= RoadClass::Residential => (3.2 + pan, 0.5, 2.3, 6.0),
        Drive | Bus | Express if class == RoadClass::Tertiary => (3.4 + pan, 0.5, 2.7, 5.6),
        Drive | Bus | Express => (3.4 + pan, 0.35 + pan / 4.0, 2.7, 5.6),
        CenterTurn => (3.5, 0.4, 2.7, 5.0),
        Parking => (2.5, 0.45, 1.8, 3.6),
        Bike => (1.7 + pan / 2.0, 0.35, 1.1, 3.0),
        Shoulder if class == RoadClass::Motorway => (2.7, 1.2, 0.4, 6.0),
        Shoulder => (1.8, 1.0, 0.4, 4.5),
        Median => (2.0, 1.0, 0.6, 6.0),
    }
}

/// Width to assume when only the kind is known.
pub fn usual_width(k: LaneKind) -> f32 {
    widths(k, false, RoadClass::Primary).0 as f32
}

fn travels(k: LaneKind) -> bool {
    matches!(k, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
}

/// How a boundary between lanes is painted.
struct Border {
    /// Cost of finding no paint.
    bare: f64,
    yellow: bool,
    /// Whether the line is solid, when only one style makes sense.
    solid: Option<bool>,
}

fn border(a: &Lane, b: &Lane, one_way: bool, class: RoadClass) -> Border {
    use LaneKind::*;
    let quiet = class >= RoadClass::Tertiary;
    let has = |k| a.kind == k || b.kind == k;
    let line = |bare, yellow, solid| Border {
        bare,
        yellow,
        solid,
    };
    if has(CenterTurn) {
        return line(1.8, true, None);
    }
    if has(Median) {
        return line(1.8, true, Some(true));
    }
    if a.forward != b.forward {
        return line(if quiet { 0.3 } else { 1.0 }, true, Some(true));
    }
    if has(Parking) {
        return line(0.2, false, Some(true));
    }
    if has(Bike) {
        return line(1.2, false, Some(true));
    }
    if has(Shoulder) {
        return line(0.6, one_way && a.kind == Shoulder, Some(true));
    }
    // Solid lines set off turn pockets and bus lanes.
    let solid = if a.kind != b.kind {
        Some(true)
    } else {
        (a.turns == 0 && b.turns == 0).then_some(false)
    };
    line(if quiet { 0.7 } else { 1.0 }, false, solid)
}

struct Paint<'a> {
    stripes: &'a [Stripe],
    arrows: &'a [Arrow],
    median: Option<(f64, f64)>,
    /// Whether anyone looked for paint.
    seen: bool,
    /// What paint gains along the street's width, by the border expected.
    gains: [OnceCell<Vec<f64>>; 6],
}

fn weight(s: &Stripe) -> f64 {
    (s.duty / 0.25).min(1.0)
}

/// Cost of an arrow in a lane.
fn arrow(l: &Lane, a: &Arrow) -> f64 {
    let cost = match l.kind {
        LaneKind::CenterTurn if a.turns == TURN_LEFT => -1.2,
        k if !travels(k) || l.forward != a.forward => 2.5,
        _ if l.turns & a.turns != 0 => -1.5,
        _ if l.turns == 0 => -0.8,
        _ => 0.8,
    };
    cost * a.weight
}

/// Lays `lanes` between the curbs, `width` meters apart, and returns their
/// widths and the cost.  Stripes are in meters from the left curb.
fn place(lanes: &[Lane], width: f64, class: RoadClass, paint: &Paint) -> Option<(Vec<f64>, f64)> {
    let n = (width / GRID).round() as usize;
    let one_way = lanes.iter().all(|l| l.forward) || lanes.iter().all(|l| !l.forward);
    let last = lanes.len() - 1;
    let next = |i: usize, outward: bool| {
        let k = if lanes[i].forward == outward {
            i + 1
        } else {
            i.wrapping_sub(1)
        };
        lanes.get(k).map(|l| l.kind)
    };
    let buffer = |i: usize| {
        lanes[i].kind == LaneKind::Shoulder
            && next(i, true) == Some(LaneKind::Bike)
            && next(i, false) == Some(LaneKind::Parking)
    };
    let barrier = (0..lanes.len()).any(|i| {
        lanes[i].kind == LaneKind::Shoulder && next(i, true) == Some(LaneKind::Bike) && !buffer(i)
    });
    let spec: Vec<_> = lanes
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let curb = i == 0 || i == last;
            let mut usual = widths(l.kind, curb, class);
            if paint.seen && (curb && travels(l.kind) || l.kind == LaneKind::Bike) {
                usual.3 += 1.0;
            }
            match l.kind {
                // Cities make room for the barrier by narrowing the lanes.
                k if barrier && travels(k) => {
                    (if curb { 3.3 } else { 3.1 }, 0.15, usual.2, usual.3)
                }
                LaneKind::Shoulder if buffer(i) => (0.9, 0.3, 0.4, 1.8),
                LaneKind::Shoulder if barrier => (2.5, 0.5, usual.2, usual.3),
                _ => usual,
            }
        })
        .collect();
    if paint.median.is_some() && !lanes.iter().any(|l| l.kind == LaneKind::Median) {
        return None;
    }
    let (least, most) = spec.iter().fold((0.0, 0.0), |s, w| (s.0 + w.2, s.1 + w.3));
    if width < least - 0.3 || width > most + 0.3 {
        return None;
    }
    // Gain from paint near each place, for either color expected.
    let gain = |b: &Border| -> Vec<f64> {
        let yellow = b.yellow;
        (0..=n)
            .map(|i| {
                let x = i as f64 * GRID;
                let near = |s: &&Stripe| (s.at - x).abs() < 0.3;
                let value = |s: &Stripe| {
                    let hue = if s.yellow == yellow { 1.0 } else { 0.55 };
                    let style = match b.solid {
                        Some(true) if s.duty < 0.5 => 0.7,
                        Some(false) if s.duty > 0.75 => 0.2,
                        _ => 1.0,
                    };
                    2.7 * weight(s) * hue * style * (1.0 - ((s.at - x) / 0.3).powi(2) * 0.4)
                };
                paint
                    .stripes
                    .iter()
                    .filter(near)
                    .map(value)
                    .fold(0.0, f64::max)
            })
            .collect()
    };
    let limits =
        |w: &(f64, f64, f64, f64)| ((w.2 / GRID).round() as usize, (w.3 / GRID).round() as usize);
    let arrows: Vec<(usize, &Arrow)> = paint
        .arrows
        .iter()
        .map(|a| (((a.at / GRID).round() as usize).clamp(1, n), a))
        .collect();
    let mut best = vec![f64::INFINITY; n + 1];
    best[0] = 0.0;
    let mut back: Vec<Vec<u16>> = Vec::with_capacity(lanes.len());
    for (k, &(mean, sd, lo, hi)) in spec.iter().enumerate() {
        let mut next = vec![f64::INFINITY; n + 1];
        let mut from = vec![0u16; n + 1];
        let (lo, hi) = limits(&(mean, sd, lo, hi));
        // A lane may take up much room at the curb, where the paint shows no
        // parking.
        let wide = paint.seen && (k == 0 || k == last) && travels(lanes[k].kind);
        let above = match lanes[k].kind {
            _ if wide => 0.9,
            kind if paint.seen && travels(kind) => 0.7,
            // Paint may keep traffic away from bikes.
            LaneKind::Bike if paint.seen => 0.7,
            _ => sd,
        };
        let edge = (k < last).then(|| {
            let b = border(&lanes[k], &lanes[k + 1], one_way, class);
            let raised = [k, k + 1]
                .into_iter()
                .any(|k| lanes[k].kind == LaneKind::Median && paint.median.is_some());
            let style = b.solid.map_or(0, |s| 1 + usize::from(s));
            let gains = &paint.gains[2 * style + usize::from(b.yellow)];
            (
                gains.get_or_init(|| gain(&b)),
                if raised { 0.0 } else { b.bare },
            )
        });
        let raised = paint
            .median
            .filter(|_| lanes[k].kind == LaneKind::Median)
            .map(|m| (m.0 / GRID, m.1 / GRID));
        let unusual: Vec<f64> = (lo..=hi)
            .map(|w| {
                let off = w as f64 * GRID - mean;
                let z = off / if off > 0.0 { above } else { sd };
                // Far misses count in proportion.
                if z.abs() < 2.0 {
                    z * z / 2.0
                } else {
                    2.0 * z.abs() - 2.0
                }
            })
            .collect();
        let pointed: Vec<(usize, f64)> = arrows
            .iter()
            .map(|(x, a)| (*x, arrow(&lanes[k], a)))
            .collect();
        // Leave room for the other lanes.
        let (least, most) = spec[k + 1..]
            .iter()
            .map(limits)
            .fold((0, 0), |s, w| (s.0 + w.0, s.1 + w.1));
        for end in lo.max(n.saturating_sub(most))..=n.saturating_sub(least) {
            for w in lo..=hi.min(end) {
                let start = best[end - w];
                if start.is_finite() {
                    let c = start
                        + if let Some((a, b)) = raised {
                            ((end - w) as f64 - a).abs() + (end as f64 - b).abs()
                        } else {
                            unusual[w - lo]
                        }
                        + pointed
                            .iter()
                            .filter(|(x, _)| end - w < *x && *x <= end)
                            .map(|(_, cost)| cost)
                            .sum::<f64>();
                    if c < next[end] {
                        next[end] = c;
                        from[end] = w as u16;
                    }
                }
            }
            if let Some((gain, bare)) = edge
                && next[end].is_finite()
            {
                let g = gain[end];
                next[end] += if g > 0.4 {
                    -g
                } else if paint.seen {
                    bare
                } else {
                    0.0
                };
            }
        }
        best = next;
        back.push(from);
    }
    if !best[n].is_finite() {
        return None;
    }
    let mut out = vec![0.0; lanes.len()];
    let mut at = n;
    for k in (0..lanes.len()).rev() {
        let w = back[k][at] as usize;
        out[k] = w as f64 * width / n as f64;
        at -= w;
    }
    Some((out, best[n]))
}

/// Lanes for traffic in one direction, left to right along the street, and
/// what lies beyond toward the curb.
#[derive(Clone)]
struct Half {
    travel: Vec<Lane>,
    side: Vec<LaneKind>,
}

/// Cost of a change from what the map says.
fn changed(from: &[LaneKind], to: &[LaneKind], street: Street) -> f64 {
    let guessed = street.guessed();
    let curbs = !street.fast && !street.shared && street.parks && street.adds == [true; 2];
    let extra = |a: &[LaneKind], b: &[LaneKind], bike: f64| -> f64 {
        a.iter()
            .filter(|k| !b.contains(k))
            .map(|k| match k {
                LaneKind::Bike => bike,
                LaneKind::Drive => street.turn_lane,
                LaneKind::Parking if !street.parks => 6.0,
                LaneKind::Parking if street.fast || street.shared => 2.5,
                LaneKind::Parking => 1.0,
                LaneKind::Shoulder if curbs => 3.0,
                _ => 1.2,
            })
            .sum()
    };
    // Mappers seldom invent a bike lane, or miss one.
    let lost = extra(from, to, 5.0) * if guessed { 0.3 } else { 1.0 };
    let won = extra(to, from, 4.5) * if guessed { 0.7 } else { 1.0 };
    lost + won
}

/// Changes to the number of lanes for traffic one way.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Keep,
    /// One more, beside the median, where pockets open.
    Add,
    Double,
    /// One plain lane fewer.
    Drop,
    /// Before a turn pocket opens.
    Close,
}

impl Step {
    fn cost(self) -> f64 {
        match self {
            Self::Keep => 0.0,
            Self::Close => 1.0,
            Self::Double => 3.5,
            _ => 2.0,
        }
    }
}

fn resized(travel: &[Lane], by: Step) -> Option<Vec<Lane>> {
    let mut v = travel.to_vec();
    match by {
        Step::Keep => {}
        Step::Add => {
            let ahead = travel.iter().any(|l| l.forward);
            let drives = |l: &&mut Lane| l.kind == LaneKind::Drive;
            let inner = if ahead {
                v.iter_mut().find(drives)?
            } else {
                v.iter_mut().rfind(drives)?
            };
            // Of two inner lanes, only the first is sure to turn.
            let l = *inner;
            if l.turns == TURN_LEFT {
                inner.turns = 0;
            }
            let turns = if l.turns == TURN_LEFT { l.turns } else { 0 };
            let i = if ahead { 0 } else { v.len() };
            v.insert(i, Lane { turns, ..l });
        }
        Step::Double => return resized(&resized(travel, Step::Add)?, Step::Add),
        Step::Close => {
            let pocket = |l: &Lane| l.kind == LaneKind::Drive && l.turns & 7 == TURN_LEFT;
            let right = |l: &Lane| l.kind == LaneKind::Drive && l.turns & 7 == TURN_RIGHT;
            let i = v.iter().position(pocket).or(v.iter().position(right))?;
            v.remove(i);
            if !v.iter().any(|l| travels(l.kind)) {
                return None;
            }
        }
        Step::Drop => {
            if v.len() < 2 {
                return None;
            }
            // A plain lane goes first, and one with turn arrows last.
            let i = (0..v.len())
                .filter(|&i| v[i].kind == LaneKind::Drive)
                .min_by_key(|&i| (v[i].turns != 0, i))?;
            v.remove(i);
        }
    }
    Some(v)
}

/// `center` is a center turn lane, or a median when only paint parts the
/// directions.
fn assemble(back: &Half, center: Option<LaneKind>, ahead: &Half, one_way: bool) -> Vec<Lane> {
    let flat = |kind, forward| Lane {
        kind,
        forward,
        width: 0.0,
        turns: match kind {
            LaneKind::Drive => TURN_RIGHT,
            LaneKind::CenterTurn => TURN_LEFT,
            _ => 0,
        },
    };
    let mut v: Vec<Lane> = Vec::new();
    v.extend(back.side.iter().rev().map(|&k| flat(k, one_way)));
    v.extend(&back.travel);
    v.extend(center.map(|k| flat(k, true)));
    v.extend(&ahead.travel);
    v.extend(ahead.side.iter().map(|&k| flat(k, true)));
    v
}

/// The best lanes between curbs `width` meters apart, and the best that keep
/// to the map.  `marks` are `None` when nobody has looked.
pub fn choose(
    lanes: &[Lane],
    width: f64,
    street: Street,
    marks: Option<Marks>,
) -> Option<(Layout, Option<Layout>)> {
    let mut all = options(lanes, width, street, marks, 1);
    for l in all.iter_mut().flat_map(|l| &mut l.lanes) {
        painted(l);
    }
    let kept = all
        .iter()
        .position(|l| l.edits == 0.0)
        .map(|i| all[i].clone());
    (!all.is_empty()).then(|| (all.swap_remove(0), kept))
}

/// Turns the median of `options` into the lane which stands for painted ground.
pub fn painted(l: &mut Lane) {
    if l.kind == LaneKind::Median {
        l.kind = LaneKind::Shoulder;
    }
}

/// Paint with the lines at the curbs left out.
fn trimmed(stripes: &[Stripe], width: f64) -> Vec<Stripe> {
    // The joint between gutter and asphalt looks like a line.
    let inner = |s: &&Stripe| s.at > 0.75 && s.at < width - 0.75;
    stripes.iter().filter(inner).copied().collect()
}

/// Lays the given kinds of lanes by the paint, and returns the lanes with their
/// widths and the cost.
pub fn lay(lanes: &[Lane], width: f64, street: Street, marks: Marks) -> Option<Layout> {
    let stripes = trimmed(marks.stripes, width);
    let paint = Paint {
        stripes: &stripes,
        arrows: marks.arrows,
        median: marks.median,
        seen: true,
        gains: Default::default(),
    };
    let (w, cost) = place(lanes, width, street.class, &paint)?;
    Some(Layout {
        lanes: sized(lanes, &w),
        cost,
        edits: 0.0,
    })
}

fn sized(lanes: &[Lane], widths: &[f64]) -> Vec<Lane> {
    let with = |(l, w): (&Lane, &f64)| Lane {
        width: *w as f32,
        ..*l
    };
    lanes.iter().zip(widths).map(with).collect()
}

/// How many of the lines which these lanes need show in the paint, and how many
/// they need.  A `raised` median needs none.
pub fn support(
    lanes: &[Lane],
    class: RoadClass,
    stripes: &[Stripe],
    raised: bool,
) -> (usize, usize) {
    let one_way = lanes.iter().all(|l| l.forward);
    let mut at = 0.0;
    let (mut found, mut needed) = (0, 0);
    for l in lanes.windows(2) {
        at += f64::from(l[0].width);
        let b = border(&l[0], &l[1], one_way, class);
        let curb = raised && l.iter().any(|l| l.kind == LaneKind::Median);
        if b.bare >= 0.6 && !curb {
            needed += 1;
            let near = |s: &Stripe| (s.at - at).abs() < 0.4 && s.duty > 0.12;
            found += usize::from(stripes.iter().any(near));
        }
    }
    (found, needed)
}

/// Whether lane `i` is a median of paint alone.
fn painted_median(lanes: &[Lane], i: usize) -> bool {
    lanes[i].kind == LaneKind::Shoulder
        && i > 0
        && lanes
            .get(i + 1)
            .is_some_and(|r| r.forward != lanes[i - 1].forward)
}

/// All lanes which fit between curbs `width` meters apart.
pub fn all(lanes: &[Lane], width: f64, street: Street) -> Vec<Layout> {
    let mut all = options(lanes, width, street, None, usize::MAX);
    all.iter_mut().flat_map(|l| &mut l.lanes).for_each(painted);
    all
}

/// Least and greatest width of a lane away from the curb.
pub fn limits(k: LaneKind, class: RoadClass) -> (f64, f64) {
    let (_, _, least, most) = widths(k, false, class);
    (least, most)
}

/// The `most` best ways to lay lanes between curbs `width` meters apart, best
/// first, and then the best that keep to the map.  A median of paint alone
/// comes as a lane of the kind `Median`.
pub fn options(
    lanes: &[Lane],
    width: f64,
    street: Street,
    marks: Option<Marks>,
    most: usize,
) -> Vec<Layout> {
    let reversed = lanes.iter().all(|l| !l.forward);
    let class = street.class;
    let one_way = reversed || lanes.iter().all(|l| l.forward);
    if reversed || lanes.is_empty() || lanes.iter().any(|l| l.kind == LaneKind::Median) {
        return vec![];
    }
    let seen = marks.is_some();
    let stripes = trimmed(marks.map_or(&[], |m| m.stripes), width);
    let paint = Paint {
        stripes: &stripes,
        arrows: marks.map_or(&[], |m| m.arrows),
        median: marks.and_then(|m| m.median),
        seen,
        gains: Default::default(),
    };
    let Some(first) = lanes.iter().position(|l| travels(l.kind)) else {
        return vec![];
    };
    let last = lanes.iter().rposition(|l| travels(l.kind)).unwrap_or(first);
    let middle = (first..=last).find_map(|i| match lanes[i].kind {
        LaneKind::CenterTurn => Some(LaneKind::CenterTurn),
        _ => painted_median(lanes, i).then_some(LaneKind::Median),
    });
    let of = |forward: bool| -> Vec<Lane> {
        (first..=last)
            .filter(|&i| !painted_median(lanes, i))
            .map(|i| lanes[i])
            .filter(|l| l.kind != LaneKind::CenterTurn && l.forward == forward)
            .collect()
    };
    let back = Half {
        travel: if one_way { vec![] } else { of(false) },
        side: lanes[..first].iter().rev().map(|l| l.kind).collect(),
    };
    let ahead = Half {
        travel: of(true),
        side: lanes[last + 1..].iter().map(|l| l.kind).collect(),
    };
    let parked = |s: &[LaneKind]| s.contains(&LaneKind::Parking);
    let sides = |now: &[LaneKind], turns: bool, adds: bool| -> Vec<Vec<LaneKind>> {
        let mut v: Vec<Vec<LaneKind>> = SIDES.iter().map(|s| s.to_vec()).collect();
        v.retain(|s| turns && seen || !s.contains(&LaneKind::Drive));
        if !v.iter().any(|s| s == now) {
            v.push(now.to_vec());
        }
        if !seen {
            // Width alone cannot tell a bike lane.
            let bikes = |s: &[LaneKind]| s.iter().filter(|k| **k == LaneKind::Bike).count();
            v.retain(|s| {
                bikes(s) == bikes(now)
                    && (s.len() < 3 || s == now)
                    && (adds || parked(now) || !parked(s))
            });
        }
        v
    };
    let steps: &[Step] = if seen {
        &[Step::Keep, Step::Close, Step::Add, Step::Double, Step::Drop]
    } else {
        &[Step::Keep]
    };
    // Of the bus streets surveyed from photos, most this wide have a center
    // turn lane, and few narrower ones do.
    let travel = back.travel.len() + ahead.travel.len();
    let pocket = lanes.iter().any(|l| l.turns == TURN_LEFT);
    let roomy = !pocket && class <= RoadClass::Tertiary && width >= 12.0 + 2.25 * travel as f64;
    // Without paint, both sides of a street look alike.
    let even = !seen && !one_way && back.side == ahead.side;
    let new = |now: &[LaneKind], side: &[LaneKind]| parked(side) && !parked(now);
    // Streets wide enough for a center lane seldom have parking off the map.
    let parks = |left: &[LaneKind], right: &[LaneKind]| {
        !seen && (new(&back.side, left) || new(&ahead.side, right))
    };
    // Cars park only on the side where fewer were counted.
    let emptier = |left: &[LaneKind], right: &[LaneKind]| {
        parked(left) != parked(right) && street.fuller.is_some_and(|f| f != parked(right))
    };
    let behind = |s: &[LaneKind]| s.ends_with(&[LaneKind::Shoulder, LaneKind::Bike]);
    let doubt = |side: &[LaneKind], now: &[LaneKind], left: bool| {
        let bikes = side.contains(&LaneKind::Bike) && !now.contains(&LaneKind::Bike);
        if left && street.parted && bikes {
            // Nobody rides along the median.
            6.0
        } else if !side.contains(&LaneKind::Parking) {
            0.0
        } else if left && street.parted {
            6.0
        } else if street.guarded[usize::from(!left)] && behind(side) {
            0.0
        } else {
            let cost = if new(now, side) {
                street.unseen
            } else {
                street.doubt
            };
            cost[usize::from(!left)]
        }
    };
    // Doubtful parking goes without a charge, and so do shoulders, which the map
    // guesses.
    let had = |side: &[LaneKind], left: bool| -> Vec<LaneKind> {
        let keep = |k: &&LaneKind| match k {
            LaneKind::Shoulder => !seen,
            LaneKind::Parking => {
                street.doubt[usize::from(!left)] == 0.0 && !(left && street.parted)
            }
            _ => true,
        };
        side.iter().filter(keep).copied().collect()
    };
    let (had_left, had_right) = (had(&back.side, true), had(&ahead.side, false));
    let moved = |now: &[LaneKind], had: &[LaneKind], side: &[LaneKind], left: bool| {
        let guarded = street.guarded[usize::from(!left)];
        if behind(side) && !behind(now) {
            return if guarded { 0.5 } else { 5.5 };
        }
        let missed = guarded && side.last() != Some(&LaneKind::Bike);
        changed(had, side, street) + if missed { 3.0 } else { 0.0 }
    };
    let centers: &[Option<LaneKind>] = match (one_way, seen) {
        (true, _) => &[None],
        (_, true) => &[None, Some(LaneKind::CenterTurn), Some(LaneKind::Median)],
        _ => &[None, Some(LaneKind::CenterTurn)],
    };
    let mut kept: Option<Layout> = None;
    let mut best: Vec<Layout> = Vec::new();
    for a in steps {
        let Some(ahead_travel) = resized(&ahead.travel, *a) else {
            continue;
        };
        for b in if one_way { &[Step::Keep][..] } else { steps } {
            let Some(back_travel) = (if one_way {
                Some(vec![])
            } else {
                resized(&back.travel, *b)
            }) else {
                continue;
            };
            for &center in centers {
                let added = center.is_some() && center != middle;
                if center != middle && !seen && !(added && roomy) {
                    continue;
                }
                for left in sides(&back.side, !one_way, street.adds[0]) {
                    let centered = if street.shared && !left.contains(&LaneKind::Shoulder) {
                        0.5
                    } else {
                        0.0
                    };
                    for right in sides(&ahead.side, true, street.adds[1]) {
                        let same = center == middle
                            && *a == Step::Keep
                            && *b == Step::Keep
                            && left == back.side
                            && right == ahead.side;
                        let edits = a.cost()
                            + b.cost()
                            + if center == middle { 0.0 } else { 1.0 }
                            + moved(&back.side, &had_left, &left, true)
                            + moved(&ahead.side, &had_right, &right, false)
                            + doubt(&left, &back.side, true)
                            + doubt(&right, &ahead.side, false)
                            + if even && left != right { 1.5 } else { 0.0 }
                            + if emptier(&left, &right) { 0.3 } else { 0.0 }
                            + if added && roomy && parks(&left, &right) {
                                5.0
                            } else {
                                0.0
                            };
                        let marks = stripes.len() + paint.arrows.len();
                        let limit = best.get(most - 1).map(|x| x.cost);
                        if !same && limit.is_some_and(|x| edits - 3.0 * marks as f64 > x) {
                            continue;
                        }
                        let one = |travel: &Vec<Lane>, side| Half {
                            travel: travel.clone(),
                            side,
                        };
                        let list = assemble(
                            &one(&back_travel, left.clone()),
                            center,
                            &one(&ahead_travel, right),
                            one_way,
                        );
                        let Some((w, cost)) = place(&list, width, class, &paint) else {
                            continue;
                        };
                        let layout = Layout {
                            lanes: sized(&list, &w),
                            cost: cost + edits + centered,
                            edits: if same {
                                0.0
                            } else {
                                (edits + centered).max(0.01)
                            },
                        };
                        if same {
                            kept = Some(layout.clone());
                        }
                        let i = best.partition_point(|x| x.cost <= layout.cost);
                        if i < most {
                            best.insert(i, layout);
                            best.truncate(most);
                        }
                    }
                }
            }
        }
    }
    best.extend(kept);
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(kind: LaneKind, forward: bool) -> Lane {
        Lane {
            kind,
            forward,
            width: 3.4,
            turns: 0,
        }
    }

    fn kinds(l: &Layout) -> Vec<LaneKind> {
        l.lanes.iter().map(|l| l.kind).collect()
    }

    fn stripe(at: f64, duty: f64, yellow: bool) -> Stripe {
        Stripe {
            at,
            duty,
            yellow,
            beat: 0.0,
        }
    }

    fn marks(stripes: &[Stripe]) -> Marks<'_> {
        Marks {
            stripes,
            arrows: &[],
            median: None,
        }
    }

    fn street(class: RoadClass) -> Street {
        Street {
            class,
            fast: false,
            shared: false,
            parks: true,
            adds: [true; 2],
            fuller: None,
            doubt: [0.0; 2],
            unseen: [0.0; 2],
            turn_lane: 2.0,
            parted: false,
            guarded: [false; 2],
        }
    }

    #[test]
    fn leftover_width_is_parking_only_where_allowed() {
        let list = [false, true].map(|f| lane(LaneKind::Drive, f));
        let parked = |adds| {
            let street = Street {
                adds,
                ..street(RoadClass::Secondary)
            };
            let (best, _) = choose(&list, 11.8, street, None).unwrap();
            kinds(&best).contains(&LaneKind::Parking)
        };
        assert!(parked([true; 2]));
        assert!(!parked([false; 2]));
    }

    #[test]
    fn a_solid_line_sets_off_parking() {
        // Lincoln Street at Archer Place, whose bus lane allows parking.
        let list = [LaneKind::Drive, LaneKind::Drive, LaneKind::Bus].map(|k| lane(k, true));
        let paint = [
            stripe(3.4, 0.95, false),
            stripe(6.5, 0.3, false),
            stripe(9.8, 0.95, false),
        ];
        let (best, _) =
            choose(&list, 12.7, street(RoadClass::Primary), Some(marks(&paint))).unwrap();
        use LaneKind::*;
        assert_eq!(kinds(&best), [Parking, Drive, Drive, Bus]);
    }

    #[test]
    fn yellow_pairs_show_a_center_turn_lane() {
        // South Broadway at Orchard Road, as seen in DRAPP.
        let four = [false, false, true, true].map(|f| lane(LaneKind::Drive, f));
        let paint = [
            stripe(6.7, 0.32, false),
            stripe(10.4, 1.0, true),
            stripe(14.0, 1.0, true),
            stripe(17.6, 0.35, false),
        ];
        let (best, _) =
            choose(&four, 24.2, street(RoadClass::Primary), Some(marks(&paint))).unwrap();
        assert!(kinds(&best).contains(&LaneKind::CenterTurn));
        let travel = best.lanes.iter().filter(|l| travels(l.kind)).count();
        assert_eq!(travel, 4);
        let sum: f32 = best.lanes.iter().map(|l| l.width).sum();
        assert!((sum - 24.2).abs() < 0.01);
    }

    #[test]
    fn wide_streets_have_a_center_turn_lane() {
        // South Quebec Street, and a street without room for one.
        let four = [false, false, true, true].map(|f| lane(LaneKind::Drive, f));
        let best = |width| {
            let best = choose(&four, width, street(RoadClass::Secondary), None);
            kinds(&best.unwrap().0)
        };
        use LaneKind::*;
        let quebec = [Shoulder, Drive, Drive, CenterTurn, Drive, Drive, Shoulder];
        assert_eq!(best(23.7), quebec);
        assert!(!best(18.0).contains(&CenterTurn));
    }

    #[test]
    fn cars_park_on_both_sides() {
        // North Sable Boulevard at 13th Avenue.
        let two = [false, true].map(|f| lane(LaneKind::Drive, f));
        let (best, _) = choose(&two, 15.1, street(RoadClass::Tertiary), None).unwrap();
        use LaneKind::*;
        assert_eq!(kinds(&best), [Parking, Drive, Drive, Parking]);
    }

    #[test]
    fn cars_park_where_more_of_them_were_counted() {
        let two = [false, true].map(|f| lane(LaneKind::Drive, f));
        use LaneKind::*;
        for (fuller, lanes) in [
            (false, [Parking, Drive, Drive]),
            (true, [Drive, Drive, Parking]),
        ] {
            let street = Street {
                fuller: Some(fuller),
                ..street(RoadClass::Residential)
            };
            let (best, _) = choose(&two, 9.0, street, None).unwrap();
            assert_eq!(kinds(&best), lanes);
        }
    }

    #[test]
    fn nobody_parks_in_a_roundabout() {
        let map = [lane(LaneKind::Drive, true)];
        let round = Street {
            parks: false,
            ..street(RoadClass::Tertiary)
        };
        let around = choose(&map, 6.2, round, None).unwrap().0;
        assert!(!kinds(&around).contains(&LaneKind::Parking));
        let street = choose(&map, 6.2, street(RoadClass::Tertiary), None);
        assert!(kinds(&street.unwrap().0).contains(&LaneKind::Parking));
    }

    #[test]
    fn a_barrier_stands_between_traffic_and_bikes() {
        // Baseline Road in Boulder, whose barriers are 6.3 m from the median.
        use LaneKind::*;
        let list = [Drive, Drive, Shoulder, Bike].map(|k| lane(k, true));
        let street = Street {
            fast: true,
            ..street(RoadClass::Secondary)
        };
        let (best, _) = choose(&list, 11.3, street, None).unwrap();
        assert_eq!(kinds(&best), [Drive, Drive, Shoulder, Bike]);
        assert!(best.lanes[0].width + best.lanes[1].width < 6.6);
    }

    #[test]
    fn bikes_ride_behind_parked_cars() {
        // Stout Street at 20th Street, as seen in DRAPP.
        use LaneKind::*;
        let list = [Parking, Drive, Drive, Parking].map(|k| lane(k, true));
        let paint = [
            stripe(2.3, 0.22, false),
            stripe(6.0, 0.62, false),
            stripe(9.5, 0.27, false),
            stripe(13.1, 0.87, false),
        ];
        let street = Street {
            guarded: [false, true],
            ..street(RoadClass::Secondary)
        };
        let (best, _) = choose(&list, 14.7, street, Some(marks(&paint))).unwrap();
        assert_eq!(
            kinds(&best),
            [Parking, Drive, Drive, Parking, Shoulder, Bike]
        );
    }

    #[test]
    fn a_narrow_street_loses_its_guessed_parking() {
        let list = [
            lane(LaneKind::Parking, false),
            lane(LaneKind::Drive, false),
            lane(LaneKind::Drive, true),
            lane(LaneKind::Parking, true),
        ];
        let (best, _) = choose(&list, 6.8, street(RoadClass::Residential), None).unwrap();
        assert_eq!(kinds(&best), [LaneKind::Drive; 2]);
    }
}
