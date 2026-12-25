//! Rounds the curbs of the drawn ground.
//!
//! The ground which wheels touch has short, straight pieces of curb with sharp
//! edges.  [`rounded`] draws finer curves through the same corners, and rolls
//! the edge between the face and the top, without moving a curb by more than
//! 3 cm.

use std::borrow::Cow;

use glam::{Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_world::surface::{Ground, Sheet, Triangle};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::ground::places;

/// Greatest distance in meters which new points move in each pass over the
/// curves, below the width of a curb's face, which would fold over otherwise.
const PASSES: [f32; 2] = [0.024, 0.008];
/// Radius of the rolled edge.
const ROLL: f32 = 0.022;
/// Radians between two pieces of a curve which still look smooth, and between
/// two sides of a corner which is meant to be sharp.
const TURN: std::ops::Range<f32> = 0.07..0.6;
/// Pieces longer than this many meters are straight streets.
const LONGEST: f32 = 3.0;

/// A number from [`places`].
type Place = u32;
type Side = (Place, Place);

fn side(a: Place, b: Place) -> Side {
    (a.min(b), a.max(b))
}

/// Whether each place is an end of one of the sides.
fn ends<'a>(places: &[Place], sides: impl Iterator<Item = &'a Side>) -> Vec<bool> {
    let mut ends = vec![false; count(places)];
    for s in sides {
        ends[s.0 as usize] = true;
        ends[s.1 as usize] = true;
    }
    ends
}

fn count(places: &[Place]) -> usize {
    places.iter().max().map_or(0, |p| *p as usize + 1)
}

/// Strips which follow the curb; 0 for all else.
fn band(g: Ground) -> u8 {
    match g {
        Ground::Gutter => 1,
        Ground::CurbFace => 2,
        Ground::CurbTop => 3,
        Ground::Sidewalk => 4,
        _ => 0,
    }
}

/// Ground at the level of the wheels.
fn low(g: Ground) -> bool {
    matches!(
        g,
        Ground::Road(_) | Ground::Gutter | Ground::BusPad | Ground::TrackSlab
    )
}

pub fn rounded(sheet: &Sheet) -> Cow<'_, Sheet> {
    if !sheet.triangles.iter().any(|t| t.ground == Ground::CurbFace) {
        return Cow::Borrowed(sheet);
    }
    let mut out = sheet.clone();
    let mut places = places(&out.positions);
    // Each pass halves the turns.
    for most in PASSES {
        bend(&mut out, &mut places, most);
    }
    roll(&mut out, &places);
    Cow::Owned(out)
}

/// Splits the pieces of curved lines, and moves the new points onto the curve.
fn bend(sheet: &mut Sheet, places: &mut Vec<Place>, most: f32) {
    let first = count(places) as Place;
    let mut middles: HashMap<Side, (Vec3, Place)> = middles(sheet, places, most)
        .into_iter()
        .zip(first..)
        .map(|((s, at), place)| (s, (at, place)))
        .collect();
    for _ in 0..4 {
        match split(sheet, places, &middles) {
            Ok(finer) => {
                (*sheet, *places) = finer;
                return;
            }
            Err(folded) => {
                for s in folded {
                    middles.remove(&s);
                }
            }
        }
    }
}

/// New points on the lines between strips.
fn middles(sheet: &Sheet, places: &[Place], most: f32) -> HashMap<Side, Vec3> {
    let mut sides: HashMap<Side, (u8, u8)> = HashMap::default();
    let mut at = vec![Vec3::ZERO; count(places)];
    for t in &sheet.triangles {
        let b = band(t.ground);
        if b == 0 {
            continue;
        }
        let p = t.v.map(|i| places[i as usize]);
        for k in 0..3 {
            at[p[k] as usize] = sheet.positions[t.v[k] as usize];
            let bands = sides.entry(side(p[k], p[(k + 1) % 3])).or_insert((0, 0));
            *bands = (bands.1, b);
        }
    }
    let at = |p: Place| at[p as usize];
    // Neighbors along the line between the same two strips, and their count.
    let mut lines: HashMap<(Place, u8, u8), ([Place; 2], usize)> = HashMap::default();
    sides.retain(|s, bands| {
        let (a, b) = *bands;
        if a == b {
            return false;
        }
        let (a, b) = (a.min(b), a.max(b));
        for (from, to) in [*s, (s.1, s.0)] {
            let (next, count) = lines.entry((from, a, b)).or_default();
            if let Some(n) = next.get_mut(*count) {
                *n = to;
            }
            *count += 1;
        }
        *bands = (a, b);
        true
    });
    // Direction of the curve at `p` on the way to `q`, and the turn there.
    let tangent = |p: Place, q: Place, a: u8, b: u8| -> Option<(Vec2, f32)> {
        let ([x, y], 2) = lines[&(p, a, b)] else {
            return None;
        };
        let before = if x == q { y } else { x };
        let into = (at(p) - at(before)).truncate();
        let onto = (at(q) - at(p)).truncate();
        let (came, goes) = (into.length(), onto.length());
        let (into, onto) = (into.normalize_or_zero(), onto.normalize_or_zero());
        let turn = into.perp_dot(onto).atan2(into.dot(onto)).abs();
        let along = if came > 2.5 * goes {
            into
        } else if goes > 2.5 * came {
            onto
        } else {
            // Exact on a circle.
            into * goes + onto * came
        };
        (turn < TURN.end).then(|| (along.normalize_or_zero(), turn))
    };
    let mut out = HashMap::default();
    for (s, (a, b)) in &sides {
        let (p, q) = (at(s.0), at(s.1));
        let length = p.truncate().distance(q.truncate());
        if !(0.05..LONGEST).contains(&length) {
            continue;
        }
        let chord = (q - p).truncate().normalize_or_zero();
        // The same curve runs back from an end where the line stops.
        let mirrored = |d: Vec2| (d - chord * d.dot(chord)) * 2.0;
        // The second looks back from the far end.
        let (sum, turn) = match (tangent(s.0, s.1, *a, *b), tangent(s.1, s.0, *a, *b)) {
            (Some(from), Some(to)) => (from.0 + to.0, from.1.max(to.1)),
            (Some(d), None) | (None, Some(d)) => (mirrored(d.0), d.1),
            _ => continue,
        };
        let bulge = (sum * length / 8.0).clamp_length_max(most);
        if turn > TURN.start && bulge.length() > 0.002 {
            out.insert(*s, (p + q) / 2.0 + bulge.extend(0.0));
        }
    }
    // Curves move further than half the width of a face, and would cross the
    // diagonals between the two edges unless those bend along.
    let mut diagonals: HashMap<Side, Vec3> = HashMap::default();
    for t in &sheet.triangles {
        if t.ground != Ground::CurbFace {
            continue;
        }
        let p = t.v.map(|i| places[i as usize]);
        let all: [Side; 3] = std::array::from_fn(|k| side(p[k], p[(k + 1) % 3]));
        let middle = |s: &Side| (at(s.0) + at(s.1)) / 2.0;
        let length = |s: &Side| at(s.0).distance_squared(at(s.1));
        let bulge = all.iter().find_map(|s| Some(*out.get(s)? - middle(s)));
        let diagonal = all
            .iter()
            .filter(|s| !sides.contains_key(s))
            .max_by(|a, b| length(a).total_cmp(&length(b)));
        if let (Some(bulge), Some(s)) = (bulge, diagonal) {
            // The triangle beside the other edge adds the other half.
            *diagonals.entry(*s).or_insert_with(|| middle(s)) += bulge / 2.0;
        }
    }
    out.extend(diagonals);
    out
}

/// The sheet with a new point on each of the given sides, and the places of
/// all points, or the sides beside which a triangle would fold over.
fn split(
    sheet: &Sheet,
    places: &[Place],
    middles: &HashMap<Side, (Vec3, Place)>,
) -> Result<(Sheet, Vec<Place>), Vec<Side>> {
    let ends = ends(places, middles.keys());
    let mut positions = sheet.positions.clone();
    let mut numbers = places.to_vec();
    let mut made: HashMap<(u32, u32), u32> = HashMap::default();
    let mut triangles = Vec::with_capacity(sheet.triangles.len() + middles.len() * 2);
    let mut folded = Vec::new();
    for t in &sheet.triangles {
        let p = t.v.map(|i| places[i as usize]);
        if p.iter().filter(|p| ends[**p as usize]).count() < 2 {
            triangles.push(*t);
            continue;
        }
        let sides: [Side; 3] = std::array::from_fn(|k| side(p[k], p[(k + 1) % 3]));
        let m: [Option<u32>; 3] = std::array::from_fn(|k| {
            let (at, place) = middles.get(&sides[k])?;
            let (i, j) = (t.v[k], t.v[(k + 1) % 3]);
            Some(*made.entry((i.min(j), i.max(j))).or_insert_with(|| {
                positions.push(*at);
                numbers.push(*place);
                positions.len() as u32 - 1
            }))
        });
        let v = t.v;
        let pieces: Vec<[u32; 3]> = match m {
            [None, None, None] => {
                triangles.push(*t);
                continue;
            }
            [Some(a), Some(b), Some(c)] => {
                vec![[v[0], a, c], [a, v[1], b], [c, b, v[2]], [a, b, c]]
            }
            _ if m.iter().flatten().count() == 1 => {
                let k = m.iter().position(Option::is_some).unwrap_or(0);
                let (l, r) = ((k + 1) % 3, (k + 2) % 3);
                m[k].map_or(vec![], |p| vec![[v[k], p, v[r]], [p, v[l], v[r]]])
            }
            _ => {
                let k = m.iter().position(Option::is_none).unwrap_or(0);
                let (l, r) = ((k + 1) % 3, (k + 2) % 3);
                m[l].zip(m[r]).map_or(vec![], |(p, q)| {
                    vec![[v[k], v[l], p], [v[k], p, q], [p, v[r], q]]
                })
            }
        };
        let turned = |v: &[u32; 3]| {
            let [a, b, c] = v.map(|i| positions[i as usize].truncate());
            (b - a).perp_dot(c - a) < -1e-6
        };
        if pieces.iter().any(turned) {
            folded.extend(sides.iter().filter(|s| middles.contains_key(s)));
        }
        triangles.extend(pieces.into_iter().map(|v| Triangle { v, ..*t }));
    }
    if !folded.is_empty() {
        return Err(folded);
    }
    let finer = Sheet {
        positions,
        triangles,
        level: sheet.level,
        part: sheet.part,
    };
    Ok((finer, numbers))
}

/// Replaces the sharp edge between a curb's face and the ground above by a
/// rounded one.
fn roll(sheet: &mut Sheet, places: &[Place]) {
    let at = |i: u32| sheet.positions[i as usize];
    let place = |i: u32| places[i as usize];
    let mut faces: HashSet<Side> = HashSet::default();
    for t in sheet
        .triangles
        .iter()
        .filter(|t| t.ground == Ground::CurbFace)
    {
        for k in 0..3 {
            // The face hangs below the edge.
            let v = [0, 1, 2].map(|i| t.v[(k + i) % 3]);
            let [p, q, r] = v.map(at);
            let across = (q - p).cross(r - p).normalize_or_zero();
            let into = across.cross(q - p).normalize_or_zero();
            if into.z < -0.5 && (r - p).dot(into) > 3.0 * ROLL {
                faces.insert(side(place(v[0]), place(v[1])));
            }
        }
    }
    struct Lip {
        top: [u32; 2],
        triangle: Triangle,
    }
    let mut lips = Vec::new();
    let mut inward = vec![(Vec2::ZERO, 0); count(places)];
    let ends = ends(places, faces.iter());
    for t in &sheet.triangles {
        if low(t.ground) || matches!(t.ground, Ground::CurbFace | Ground::Wall) {
            continue;
        }
        for k in 0..3 {
            let top = [t.v[k], t.v[(k + 1) % 3]];
            let spots = top.map(place);
            if !(ends[spots[0] as usize] && faces.contains(&side(spots[0], spots[1]))) {
                continue;
            }
            let [p, q] = top.map(at);
            let into = (q - p).truncate().perp().normalize_or_zero();
            for e in spots {
                let (sum, sides) = &mut inward[e as usize];
                *sum += into;
                *sides += 1;
            }
            lips.push(Lip { top, triangle: *t });
        }
    }
    // The rounding ends in a point, e.g., at a ramp, but goes on in the next tile.
    let into = |i: u32| {
        let (sum, sides) = inward[place(i) as usize];
        let q = at(i).truncate();
        let beyond = q.min_element() < 0.01 || q.max_element() > TILE_SIZE as f32 - 0.01;
        let reach = if sides > 1 || beyond { ROLL } else { 0.0 };
        (sides > 0).then(|| sum.normalize_or_zero() * reach)
    };
    let mut positions = sheet.positions.clone();
    let (mut tops, mut fronts) = (HashMap::default(), HashMap::default());
    let mut triangles: Vec<Triangle> = sheet.triangles.clone();
    for t in &mut triangles {
        if low(t.ground) || t.ground == Ground::Wall {
            continue;
        }
        let face = t.ground == Ground::CurbFace;
        let moved = if face { &mut fronts } else { &mut tops };
        for i in t.v.iter_mut().filter(|i| ends[place(**i) as usize]) {
            let p = at(*i);
            let Some(d) = into(*i) else {
                continue;
            };
            *i = *moved.entry(*i).or_insert_with(|| {
                positions.push(if face {
                    p - Vec3::Z * d.length()
                } else {
                    p + d.extend(0.0)
                });
                positions.len() as u32 - 1
            });
        }
    }
    // The middle and the foot of the rounding, which shade apart from the face.
    let mut rounds: HashMap<Place, [u32; 2]> = HashMap::default();
    for l in &lips {
        let [a, b] = l.top.map(|i| {
            let p = at(i);
            let d = into(i).unwrap_or_default();
            let [middle, foot] = *rounds.entry(place(i)).or_insert_with(|| {
                let r = d.length();
                positions.push(p + (d.extend(0.0) - Vec3::Z * r) * 0.293);
                positions.push(p - Vec3::Z * r);
                let n = positions.len() as u32;
                [n - 2, n - 1]
            });
            [tops[&i], middle, foot]
        });
        for k in 0..2 {
            let quad = [b[k], a[k], a[k + 1], b[k + 1]];
            for v in [[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]] {
                triangles.push(Triangle {
                    v,
                    ground: Ground::CurbTop,
                    ..l.triangle
                });
            }
        }
    }
    sheet.positions = positions;
    sheet.triangles = triangles;
}

#[cfg(test)]
mod tests {
    use rtd_core::world::Surface;

    use super::*;

    /// Strips around a quarter circle of 4.6 m, in steps of 0.2 radians.
    fn corner() -> Sheet {
        const STRIPS: [(f32, f32, Ground); 4] = [
            (4.15, 0.0, Ground::Gutter),
            (4.60, 0.0, Ground::CurbFace),
            (4.63, 0.15, Ground::CurbTop),
            (4.78, 0.15, Ground::Sidewalk),
        ];
        const STEPS: u32 = 8;
        let mut s = Sheet::default();
        let mut ring = |r: f32, z: f32| {
            let first = s.positions.len() as u32;
            s.positions.extend((0..=STEPS).map(|i| {
                let d = Vec2::from_angle(i as f32 * 0.2) * r;
                Vec3::new(d.x + 100.0, d.y + 100.0, z)
            }));
            first
        };
        let mut triangles = Vec::new();
        for (i, &(r, z, ground)) in STRIPS.iter().enumerate() {
            let (far, high) = STRIPS.get(i + 1).map_or((6.3, 0.15), |s| (s.0, s.1));
            let (inner, outer) = (ring(r, z), ring(far, high));
            for k in 0..STEPS {
                let [a, b, c, d] = [inner + k, outer + k, outer + k + 1, inner + k + 1];
                triangles.extend([[a, b, c], [a, c, d]].map(|v| (v, ground)));
            }
        }
        let road = ring(4.15, 0.0);
        s.positions.push(Vec3::new(100.0, 100.0, 0.0));
        let middle = s.positions.len() as u32 - 1;
        let paved = Ground::Road(Surface::Asphalt);
        triangles.extend((0..STEPS).map(|k| ([middle, road + k, road + k + 1], paved)));
        let edge = None;
        s.triangles = triangles
            .into_iter()
            .map(|(v, ground)| Triangle { v, ground, edge })
            .collect();
        s
    }

    fn open_sides(s: &Sheet) -> usize {
        // Finer than `places`, to notice cracks.
        let key = |i: u32| (s.positions[i as usize] * 2000.0).round().as_ivec3();
        let mut open = HashSet::default();
        for t in &s.triangles {
            for k in 0..3 {
                let (a, b) = (key(t.v[k]), key(t.v[(k + 1) % 3]));
                if a != b && !open.remove(&(b, a)) {
                    open.insert((a, b));
                }
            }
        }
        open.len()
    }

    #[test]
    fn curbs_curve_without_cracks() {
        let rough = corner();
        let smooth = rounded(&rough);
        // Only the outside of the sample is open: five strips at each end, and
        // the back of the walk, which each pass splits.
        assert_eq!(open_sides(&rough), 10 + 8);
        assert_eq!(open_sides(&smooth), 10 + 8 * 4);
        // Off the circle by the flat of a side at most.
        let feet = smooth
            .triangles
            .iter()
            .filter(|t| t.ground == Ground::Gutter);
        for t in feet {
            for k in 0..3 {
                let p = t.v.map(|i| smooth.positions[i as usize].truncate() - 100.0);
                let m = (p[k] + p[(k + 1) % 3]) / 2.0;
                let outer = p[k].length().min(p[(k + 1) % 3].length()) > 4.5;
                assert!(!outer || (m.length() - 4.6).abs() < 0.008, "{m}");
            }
        }
    }
}
