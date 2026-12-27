//! Judges whether lanes read from paint may replace the lanes on the map.
//!
//! The limits come from stretches compared with photos by eye.

use std::collections::{BTreeMap, BTreeSet};

use rtd_core::world::*;

use crate::imagery::stripes::Stripe;

/// Reach of a line, in meters, and least share of the length painted.
const NEAR: f64 = 0.4;
const FAINT: f64 = 0.2;
/// Wider "bike lanes" carry cars.
const WIDEST_BIKE: f32 = 2.6;

fn travels(l: &Lane) -> bool {
    matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
}

/// Whether lane `i` lies between traffic in opposite directions, and carries
/// none through.
fn central(lanes: &[Lane], i: usize) -> bool {
    let between = || {
        let beside = i.checked_sub(1).and_then(|k| lanes.get(k));
        matches!((beside, lanes.get(i + 1)), (Some(a), Some(b)) if a.forward != b.forward)
    };
    match lanes[i].kind {
        LaneKind::CenterTurn => true,
        LaneKind::Shoulder | LaneKind::Median => between(),
        _ => false,
    }
}

/// Whether one clear yellow line, and no other, marks the left edge.
fn parted(stripes: &[Stripe]) -> bool {
    let yellow = || stripes.iter().filter(|s| s.yellow);
    let stray = |x: f64| x > 0.7 || (-2.4..-0.7).contains(&x);
    yellow().any(|s| s.at.abs() < NEAR && s.duty >= 0.6)
        && !yellow().any(|s| s.duty >= 0.15 && stray(s.at))
}

/// Tells a center turn lane, whose inner lines are dashed, from ground between
/// solid lines, which nobody may use.  A `beat` or more is a dashed line.
pub fn center(lanes: &mut [Lane], stripes: &[Stripe], width: f64, beat: f64) {
    let scale = width / lanes.iter().map(|l| f64::from(l.width)).sum::<f64>();
    let mut right = 0.0;
    for i in 0..lanes.len() {
        let left = right;
        right += f64::from(lanes[i].width) * scale;
        if !central(lanes, i) {
            continue;
        }
        let line = |x: f64| {
            let near = stripes
                .iter()
                .filter(|s| s.yellow && (s.at - x).abs() < NEAR);
            near.max_by(|a, b| a.duty.total_cmp(&b.duty))
        };
        let (Some(a), Some(b)) = (line(left), line(right)) else {
            continue;
        };
        let solid = |s: &Stripe| s.duty > 0.6 && s.beat < beat;
        let l = &mut lanes[i];
        if l.kind == LaneKind::CenterTurn && solid(a) && solid(b) {
            (l.kind, l.turns) = (LaneKind::Shoulder, 0);
        } else if l.kind == LaneKind::Shoulder
            && (2.7..=5.0).contains(&l.width)
            && a.beat.min(b.beat) >= 0.6 * beat
            && a.beat.max(b.beat) >= beat
        {
            (l.kind, l.turns) = (LaneKind::CenterTurn, TURN_LEFT);
        }
    }
}

/// Whether paint proves the lanes: every line between them shows, every strong
/// line has a reason, and the curbs lie where the map has them.  The left edge
/// may lie `moved` meters farther left, where the halves of a street part.
pub fn proven(lanes: &[Lane], map: &[Lane], stripes: &[Stripe], width: f64, moved: f64) -> bool {
    let total = |v: &[Lane]| v.iter().map(|l| f64::from(l.width)).sum::<f64>();
    let known = (total(map) + moved - width).abs() <= 0.5;
    let usual = lanes.iter().all(|l| match l.kind {
        LaneKind::Bike => l.width <= WIDEST_BIKE,
        _ => !travels(l) || l.width >= 2.7,
    });
    if !known || !usual || moved.abs() >= 0.3 && !parted(stripes) {
        return false;
    }
    let scale = width / total(lanes);
    let mut at = 0.0;
    let borders: Vec<f64> = lanes[..lanes.len() - 1]
        .iter()
        .map(|l| {
            at += f64::from(l.width) * scale;
            at
        })
        .collect();
    let line = |x: f64, yellow: bool| {
        let near = |s: &&Stripe| (s.at - x).abs() < NEAR && (s.yellow || !yellow);
        stripes
            .iter()
            .filter(near)
            .map(|s| s.duty)
            .fold(0.0, f64::max)
    };
    let mut middle = Vec::new();
    for (i, &x) in borders.iter().enumerate() {
        let (a, b) = (&lanes[i], &lanes[i + 1]);
        let turn = |l: &Lane| l.kind == LaneKind::CenterTurn;
        let parking = |l: &Lane| l.kind == LaneKind::Parking;
        if !parking(a) && !parking(b) && line(x, false) < FAINT {
            return false;
        }
        if (turn(a) || turn(b)) && line(x, true) < 0.15 {
            return false;
        }
        if a.forward != b.forward || central(lanes, i) || central(lanes, i + 1) {
            middle.push(x);
        }
    }
    let beyond = |x: f64, from: &[f64], reach: f64| from.iter().all(|b| (b - x).abs() > reach);
    stripes
        .iter()
        .filter(|s| s.at > 0.9 && s.at < width - 0.9)
        .all(|s| {
            let odd = s.duty > 0.5 && beyond(s.at, &borders, 0.9);
            let stray = s.yellow && s.at > 1.2 && s.duty > 0.3 && beyond(s.at, &middle, 0.7);
            !odd && !stray
        })
}

/// Whether a line between lanes of the same kinds lies 0.3 m or more from the
/// map's.
pub fn shifted(map: &[Lane], seen: &[Lane]) -> bool {
    let borders = |v: &[Lane]| -> Vec<f32> {
        let total: f32 = v.iter().map(|l| l.width).sum();
        let mut at = 0.0;
        let inner = v[..v.len() - 1].iter();
        inner
            .map(|l| {
                at += l.width / total;
                at
            })
            .collect()
    };
    let width: f32 = seen.iter().map(|l| l.width).sum();
    map.len() == seen.len()
        && borders(map)
            .iter()
            .zip(borders(seen))
            .any(|(a, b)| (a - b).abs() * width >= 0.3)
}

/// The kinds of lanes gained and lost in either direction, e.g., `+center`.
pub fn changes(map: &[Lane], seen: &[Lane]) -> BTreeSet<String> {
    let count = |v: &[Lane]| {
        let mut n: BTreeMap<(&str, bool), i32> = BTreeMap::new();
        for (i, l) in v.iter().enumerate() {
            let between = central(v, i);
            let kind = match (l.kind, l.turns & 7) {
                (LaneKind::Shoulder | LaneKind::Median, _) if between => "gore",
                (LaneKind::Drive | LaneKind::Express, TURN_LEFT) => "left",
                (LaneKind::Drive | LaneKind::Express, TURN_RIGHT) => "right",
                (LaneKind::Drive | LaneKind::Express, _) => "through",
                (LaneKind::Bus, _) => "bus",
                (LaneKind::Bike, _) => "bike",
                (LaneKind::Parking, _) => "parking",
                (LaneKind::Shoulder, _) => "shoulder",
                (LaneKind::CenterTurn, _) => "center",
                (LaneKind::Median, _) => "median",
            };
            let way = l.forward || between;
            *n.entry((kind, way)).or_default() += 1;
        }
        n
    };
    let (a, b) = (count(map), count(seen));
    a.keys()
        .chain(b.keys())
        .filter_map(|k| {
            let of = |n: &BTreeMap<_, i32>| n.get(k).copied().unwrap_or(0);
            match of(&b) - of(&a) {
                0 => None,
                d => Some(format!("{}{}", if d > 0 { "+" } else { "-" }, k.0)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(kind: LaneKind, forward: bool, width: f32) -> Lane {
        Lane {
            kind,
            forward,
            width,
            turns: 0,
        }
    }

    fn stripe(at: f64, yellow: bool, duty: f64) -> Stripe {
        Stripe {
            at,
            duty,
            yellow,
            beat: 0.0,
        }
    }

    #[test]
    fn dashes_let_drivers_turn_from_the_center() {
        let read = |beat| {
            let mut lanes = [
                lane(LaneKind::Drive, false, 3.6),
                lane(LaneKind::CenterTurn, true, 3.6),
                lane(LaneKind::Drive, true, 3.6),
            ];
            let line = |at| Stripe {
                beat,
                ..stripe(at, true, 0.9)
            };
            center(&mut lanes, &[line(3.6), line(7.2)], 10.8, 0.22);
            lanes[1].kind
        };
        assert_eq!(read(0.5), LaneKind::CenterTurn);
        assert_eq!(read(0.05), LaneKind::Shoulder);
    }

    #[test]
    fn every_line_needs_a_reason() {
        use LaneKind::*;
        let map = [
            lane(Parking, false, 2.6),
            lane(Drive, false, 3.0),
            lane(Drive, true, 5.4),
        ];
        let seen = [
            lane(Drive, false, 3.7),
            lane(CenterTurn, true, 3.6),
            lane(Drive, true, 3.7),
        ];
        let paint = [stripe(3.7, true, 0.8), stripe(7.3, true, 0.8)];
        assert!(proven(&seen, &map, &paint, 11.0, 0.0));
        assert!(!proven(&seen, &map, &paint[..1], 11.0, 0.0));
        let more = [paint[0], paint[1], stripe(5.5, false, 0.9)];
        assert!(!proven(&seen, &map, &more, 11.0, 0.0));
        let kinds: Vec<_> = changes(&map, &seen).into_iter().collect();
        assert_eq!(kinds, ["+center", "-parking"]);
    }
}
