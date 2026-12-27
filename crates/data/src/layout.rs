//! Chooses the lanes that best explain the curbs and the paint of a street,
//! starting from the lanes that OpenStreetMap gives.

use rtd_core::world::*;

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
}

impl Street {
    pub fn of(a: &RoadEdge) -> Self {
        Self {
            class: a.class,
            fast: a.speed_limit > 17.0,
            shared: false,
            parks: !a.link,
            adds: [true; 2],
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
}

/// What a street offers besides lanes for traffic, from the traffic outward.
const SIDES: [&[LaneKind]; 5] = [
    &[],
    &[LaneKind::Parking],
    &[LaneKind::Bike],
    &[LaneKind::Shoulder],
    &[LaneKind::Bike, LaneKind::Parking],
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
        Median => (2.0, 2.0, 0.5, 8.0),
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
    /// Whether anyone looked for paint.
    seen: bool,
}

fn weight(s: &Stripe) -> f64 {
    (s.duty / 0.25).min(1.0)
}

/// Lays `lanes` between the curbs, `width` meters apart, and returns their
/// widths and the cost.  Stripes are in meters from the left curb.
fn place(lanes: &[Lane], width: f64, class: RoadClass, paint: &Paint) -> Option<(Vec<f64>, f64)> {
    let n = (width / GRID).round() as usize;
    let one_way = lanes.iter().all(|l| l.forward) || lanes.iter().all(|l| !l.forward);
    let last = lanes.len() - 1;
    let barrier = lanes.windows(2).any(|l| {
        let [inner, outer] = if l[0].forward { [0, 1] } else { [1, 0] };
        l[inner].kind == LaneKind::Shoulder && l[outer].kind == LaneKind::Bike
    });
    let spec: Vec<_> = lanes
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let curb = i == 0 || i == last;
            let usual = widths(l.kind, curb, class);
            match l.kind {
                // Cities make room for the barrier by narrowing the lanes.
                k if barrier && travels(k) => {
                    (if curb { 3.3 } else { 3.1 }, 0.15, usual.2, usual.3)
                }
                LaneKind::Shoulder if barrier => (2.5, 0.5, usual.2, usual.3),
                _ => usual,
            }
        })
        .collect();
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
    let mut best = vec![f64::INFINITY; n + 1];
    best[0] = 0.0;
    let mut back: Vec<Vec<u16>> = Vec::with_capacity(lanes.len());
    for (k, &(mean, sd, lo, hi)) in spec.iter().enumerate() {
        let mut next = vec![f64::INFINITY; n + 1];
        let mut from = vec![0u16; n + 1];
        let (lo, hi) = ((lo / GRID).round() as usize, (hi / GRID).round() as usize);
        let edge = (k < last).then(|| {
            let b = border(&lanes[k], &lanes[k + 1], one_way, class);
            (gain(&b), b.bare)
        });
        for end in lo..=n {
            if k == last && end != n {
                continue;
            }
            for w in lo..=hi.min(end) {
                let start = best[end - w];
                if start.is_finite() {
                    let z = (w as f64 * GRID - mean) / sd;
                    // Far misses count in proportion.
                    let c = start
                        + if z.abs() < 2.0 {
                            z * z / 2.0
                        } else {
                            2.0 * z.abs() - 2.0
                        };
                    if c < next[end] {
                        next[end] = c;
                        from[end] = w as u16;
                    }
                }
            }
            if let Some((gain, bare)) = &edge
                && next[end].is_finite()
            {
                let g = gain[end];
                next[end] += if g > 0.4 {
                    -g
                } else if paint.seen {
                    *bare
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
                LaneKind::Parking if !street.parks => 6.0,
                LaneKind::Parking if street.fast || street.shared => 2.5,
                LaneKind::Parking => 1.0,
                LaneKind::Shoulder if curbs => 3.0,
                _ => 1.2,
            })
            .sum()
    };
    // Mappers seldom invent a bike lane.
    let lost = extra(from, to, 5.0) * if guessed { 0.3 } else { 1.0 };
    let won = extra(to, from, 2.2) * if guessed { 0.7 } else { 1.0 };
    lost + won
}

/// Lanes with one more or fewer for traffic.
fn resized(travel: &[Lane], by: i32) -> Option<Vec<Lane>> {
    let mut v = travel.to_vec();
    match by {
        0 => {}
        1 => {
            let mut l = *travel.iter().find(|l| l.kind == LaneKind::Drive)?;
            l.turns = 0;
            // Beside the median, where pockets open.
            let i = if l.forward { 0 } else { v.len() };
            v.insert(i, l);
        }
        _ => {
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

fn assemble(back: &Half, center: bool, ahead: &Half, one_way: bool) -> Vec<Lane> {
    let flat = |kind, forward| Lane {
        kind,
        forward,
        width: 0.0,
        turns: 0,
    };
    let mut v: Vec<Lane> = Vec::new();
    v.extend(back.side.iter().rev().map(|&k| flat(k, one_way)));
    v.extend(&back.travel);
    if center {
        v.push(Lane {
            turns: TURN_LEFT,
            ..flat(LaneKind::CenterTurn, true)
        });
    }
    v.extend(&ahead.travel);
    v.extend(ahead.side.iter().map(|&k| flat(k, true)));
    v
}

/// The best lanes between curbs `width` meters apart, and the best that keep
/// to the map.  `stripes` are in meters from the left curb, and `None` when
/// nobody has looked.
pub fn choose(
    lanes: &[Lane],
    width: f64,
    street: Street,
    stripes: Option<&[Stripe]>,
) -> Option<(Layout, Option<Layout>)> {
    let (mut kept, mut best): (Option<Layout>, Option<Layout>) = (None, None);
    each(lanes, width, street, stripes, |layout, same| {
        if same {
            kept = Some(layout.clone());
        }
        if best.as_ref().is_none_or(|x| layout.cost < x.cost) {
            best = Some(layout);
        }
        best.as_ref().map_or(f64::INFINITY, |x| x.cost)
    })?;
    Some((best?, kept))
}

/// All lanes which fit between curbs `width` meters apart.
pub fn options(lanes: &[Lane], width: f64, street: Street) -> Vec<Layout> {
    let mut all = vec![];
    each(lanes, width, street, None, |layout, _| {
        all.push(layout);
        f64::INFINITY
    });
    all
}

/// Least and greatest width of a lane away from the curb.
pub fn limits(k: LaneKind, class: RoadClass) -> (f64, f64) {
    let (_, _, least, most) = widths(k, false, class);
    (least, most)
}

/// Hands each layout to `take`, and whether the layout keeps to the map.  `take`
/// returns the greatest cost of interest.
fn each(
    lanes: &[Lane],
    width: f64,
    street: Street,
    stripes: Option<&[Stripe]>,
    mut take: impl FnMut(Layout, bool) -> f64,
) -> Option<()> {
    let mut most = f64::INFINITY;
    let reversed = lanes.iter().all(|l| !l.forward);
    let class = street.class;
    let one_way = reversed || lanes.iter().all(|l| l.forward);
    if reversed || lanes.is_empty() || lanes.iter().any(|l| l.kind == LaneKind::Median) {
        return None;
    }
    let marks: Vec<Stripe> = stripes
        .unwrap_or(&[])
        .iter()
        // The joint between gutter and asphalt looks like a line.
        .filter(|s| s.at > 0.75 && s.at < width - 0.75)
        .copied()
        .collect();
    let paint = Paint {
        stripes: &marks,
        seen: stripes.is_some(),
    };
    let first = lanes.iter().position(|l| travels(l.kind))?;
    let last = lanes.iter().rposition(|l| travels(l.kind))?;
    let had_center = lanes.iter().any(|l| l.kind == LaneKind::CenterTurn);
    let of = |forward: bool| -> Vec<Lane> {
        lanes[first..=last]
            .iter()
            .filter(|l| l.kind != LaneKind::CenterTurn && l.forward == forward)
            .copied()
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
    let sides = |now: &[LaneKind], adds: bool| -> Vec<Vec<LaneKind>> {
        let mut v: Vec<Vec<LaneKind>> = SIDES.iter().map(|s| s.to_vec()).collect();
        if !v.iter().any(|s| s == now) {
            v.push(now.to_vec());
        }
        if stripes.is_none() {
            // Width alone cannot tell a bike lane.
            let bikes = |s: &[LaneKind]| s.iter().filter(|k| **k == LaneKind::Bike).count();
            v.retain(|s| bikes(s) == bikes(now) && (adds || parked(now) || !parked(s)));
        }
        v
    };
    let steps: &[i32] = if stripes.is_some() { &[0, 1, -1] } else { &[0] };
    // Of the bus streets surveyed from photos, most this wide have a center
    // turn lane, and few narrower ones do.
    let travel = back.travel.len() + ahead.travel.len();
    let pocket = lanes.iter().any(|l| l.turns == TURN_LEFT);
    let roomy = !pocket && class <= RoadClass::Tertiary && width >= 12.0 + 2.25 * travel as f64;
    // Without paint, both sides of a street look alike.
    let even = stripes.is_none() && !one_way && back.side == ahead.side;
    // Streets wide enough for a center lane seldom have parking off the map.
    let parks = |left: &[LaneKind], right: &[LaneKind]| {
        let new = |now: &[LaneKind], side: &[LaneKind]| parked(side) && !parked(now);
        stripes.is_none() && (new(&back.side, left) || new(&ahead.side, right))
    };
    for a in steps {
        let Some(ahead_travel) = resized(&ahead.travel, *a) else {
            continue;
        };
        for b in if one_way { &[0][..] } else { steps } {
            let Some(back_travel) = (if one_way {
                Some(vec![])
            } else {
                resized(&back.travel, *b)
            }) else {
                continue;
            };
            for center in [had_center, !had_center] {
                let clear = stripes.is_some() || center && roomy;
                if center && one_way || center != had_center && !clear {
                    continue;
                }
                for left in sides(&back.side, street.adds[0]) {
                    let centered = if street.shared && !left.contains(&LaneKind::Shoulder) {
                        0.5
                    } else {
                        0.0
                    };
                    for right in sides(&ahead.side, street.adds[1]) {
                        let edits = f64::from(a.abs() + b.abs()) * 2.0
                            + if center == had_center { 0.0 } else { 1.0 }
                            + changed(&back.side, &left, street)
                            + changed(&ahead.side, &right, street)
                            + if even && left != right { 1.5 } else { 0.0 }
                            + if center && roomy && !had_center && parks(&left, &right) {
                                5.0
                            } else {
                                0.0
                            };
                        if edits - 3.0 * marks.len() as f64 > most {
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
                        let lanes = list
                            .iter()
                            .zip(w)
                            .map(|(l, w)| Lane {
                                width: w as f32,
                                ..*l
                            })
                            .collect();
                        let layout = Layout {
                            lanes,
                            cost: cost + edits + centered,
                        };
                        most = take(layout, edits == 0.0);
                    }
                }
            }
        }
    }
    Some(())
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
        Stripe { at, duty, yellow }
    }

    fn street(class: RoadClass) -> Street {
        Street {
            class,
            fast: false,
            shared: false,
            parks: true,
            adds: [true; 2],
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
        let (best, _) = choose(&list, 12.7, street(RoadClass::Primary), Some(&paint)).unwrap();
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
        let (best, _) = choose(&four, 24.2, street(RoadClass::Primary), Some(&paint)).unwrap();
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
