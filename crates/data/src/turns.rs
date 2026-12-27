//! Lays right turns out so that the rear wheels of a bus stay off the curb: the
//! front goes straight on farther, and swings wide on the way out.

use std::sync::LazyLock;

use glam::{DVec2, DVec3};
use rtd_core::network::Swing;
use rtd_core::world::LaneKind;
use rtd_world::surface::paved::Paved;
use rtd_world::surface::ribbon::Drift;
use rustc_hash::FxHashMap;
use serde::Deserialize;

use crate::geom::{self, left, lerp_at, point_at};
use crate::paths::Path;
use crate::roads::Edge;

const ROUTES: &str = include_str!("../../../assets/service/route_assignments.toml");

/// Meters between places along a turn.
const STEP: f64 = 0.5;
/// Half the width of a bus.
const HALF: f64 = 1.3;
/// Meters from the front axle to the bumper.
const OVERHANG: f64 = 2.2;
/// Least room between a rear wheel and the curb.
const ROOM: f64 = 0.4;
/// Part of [`ROOM`] which a bus gives up where a corner leaves no other way.
const LAST: f64 = 0.25;
/// Meters of straight road which a turn takes before and after the arc.
const APPROACH: f64 = 24.0;
/// Farther away, the corner is where a curb would stand at this distance.
const FARTHEST: f64 = 14.0;
/// Meters from a corner's curb to the stop line of the street beside.
const STOP_LINE: f64 = 4.2;
/// Meters into the lanes of oncoming traffic which do not count.
const AGAINST: f64 = 0.1;
/// Meters into the next lane of the old street, beyond which vehicles there
/// have to brake for the bus.
const SWERVE: f64 = 1.7;
/// Cost of a way through the lanes of oncoming traffic.
const CROSSING: f64 = 1000.0;
/// Heading in radians by which a path turns right at a corner.
const TURN: f64 = 0.95;
/// The same where the path runs more than [`OVER`] meters over the curb, e.g.,
/// where a street goes on farther to the left beyond a crossing.
const SLIGHT: f64 = 0.55;
const OVER: f64 = 0.5;
/// Radians by which headings of a straight road differ.
const AGREE: f64 = 0.09;
/// Radians by which another road leads aside.
const ASIDE: f64 = 0.3;
/// Radians which the front wheels turn at most.
const LOCK: f64 = 0.65;
/// Meters into the oncoming lane which are worse than a path that is a little
/// too tight to steer.
const TOO_FAR: f64 = 1.0;
/// Meters past the far curb beyond which the old path over the near curb stays.
const FAR: f64 = 2.0;

/// What a turn needs to know about a bus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bus {
    /// Meters from the front axle to the next axle.
    base: f64,
    /// Meters from that axle back to the joint, and on to the axle behind.
    trailer: Option<(f64, f64)>,
    /// Tightest circle of the front axle which drivers use.
    radius: f64,
    /// The same at a tight corner, a little wider than at full lock.
    tight: f64,
}

const FORTY_FOOT: Bus = Bus {
    base: 7.1,
    trailer: None,
    radius: 13.0,
    tight: 12.0,
};
const COACH: Bus = Bus {
    base: 8.1,
    trailer: None,
    radius: 15.0,
    tight: 14.0,
};
const ARTICULATED: Bus = Bus {
    base: 5.8,
    trailer: Some((1.9, 5.6)),
    radius: 13.0,
    tight: 11.6,
};

/// The buses which regularly run on a route.
pub fn buses(route: &str) -> &'static [Bus] {
    #[derive(Deserialize)]
    struct File {
        route: Vec<Row>,
    }
    #[derive(Deserialize)]
    struct Row {
        id: String,
        #[serde(default)]
        vehicles: Vec<String>,
        #[serde(default)]
        alternates: Vec<String>,
    }
    static KNOWN: LazyLock<FxHashMap<String, Vec<Bus>>> = LazyLock::new(|| {
        let file: File = toml::from_str(ROUTES).expect("route_assignments.toml parses");
        let rows = file.route.into_iter().map(|r| {
            let runs = |kind: &str| {
                let mut all = r.vehicles.iter().chain(&r.alternates);
                all.any(|v| v.starts_with(kind))
            };
            let mut buses = vec![FORTY_FOOT];
            buses.extend((runs("mci") || runs("byd")).then_some(COACH));
            buses.extend(runs("newflyer").then_some(ARTICULATED));
            (r.id.clone(), buses)
        });
        rows.collect()
    });
    KNOWN.get(route).map_or(&[FORTY_FOOT], |b| b)
}

/// Edge of the pavement to the right of a turning bus.
struct Curb {
    paved: Paved,
    /// Where the curb leaves the old street and joins the new one, and the way a
    /// bus goes there.
    from: (DVec2, DVec2),
    to: (DVec2, DVec2),
    /// The same places along the path.
    along: [f64; 2],
    /// Where the turn begins and ends along the path.
    turn: [f64; 2],
    /// Least room of a right wheel which counts as clear where the streets meet
    /// the corner.  A narrow lane leaves less than [`ROOM`].
    spare: [f64; 2],
    /// Room of a wheel beside the old path, every [`STEP`] from `first`.
    beside: Vec<f64>,
    first: usize,
}

impl Curb {
    /// Meters from the corner within which the right wheels are held to the curb.
    const NEAR: f64 = 12.0;

    fn new(paved: Paved, line: &Line, turn: &Turn) -> Self {
        const AROUND: f64 = 60.0;
        let (from, before, on) = {
            let (p, on) = turn.from;
            let right = -left(on);
            // A street often narrows just before a crossing.
            let (mut edge, mut last) = (f64::INFINITY, 0.0);
            let mut at = -turn.straight[0].min(8.0);
            while at < 40.0 {
                let gap = paved.reach(p + on * at, right);
                if at > 0.0 && gap > edge + 0.3 {
                    break;
                }
                (edge, last) = (edge.min(gap), at.max(0.0));
                at += STEP;
            }
            let curb = p + on * last + right * edge.min(FARTHEST);
            let spare = (edge - HALF - 0.05).clamp(0.0, ROOM);
            (curb, spare, last)
        };
        let (to, after, back) = Self::joins(&paved, turn, from);
        let first = ((turn.start - AROUND).max(0.0) / STEP) as usize;
        let last = (((turn.end + AROUND) / STEP) as usize).min(line.heading.len());
        let beside = (first..last).map(|k| {
            let d = DVec2::from_angle(line.heading[k]);
            let gap = paved.gap(line.at(k as f64 * STEP).0 - left(d) * HALF);
            // The path may touch the curb already, e.g., at a stop.
            (gap - 0.05).clamp(-0.3, ROOM)
        });
        Self {
            beside: beside.collect(),
            first,
            paved,
            from: (from, turn.from.1),
            to: (to, turn.to.1),
            along: [turn.meets + on, turn.end - back],
            turn: [turn.start, turn.end],
            spare: [before, after],
        }
    }

    /// Where the curb of the new street begins, the spare room there, and the
    /// meters back from the end of the turn.  `from` is a place on the curb of
    /// the old street.
    fn joins(paved: &Paved, turn: &Turn, from: DVec2) -> (DVec2, f64, f64) {
        /// Meters of curb which are straight past a corner.
        const RUN: usize = (6.0 / STEP) as usize;
        let (p, d) = turn.to;
        let right = -left(d);
        let across = -left(turn.from.1);
        // The line of the old street's curb.
        let most = (p - from).dot(across) / d.dot(across).max(0.3);
        let most = most.clamp(0.0, 40.0);
        let least = -turn.straight[1].min(8.0);
        let count = ((most - least) / STEP) as usize;
        let place = |i: usize| p - d * (most - i as f64 * STEP);
        let gaps: Vec<f64> = (0..=count).map(|i| paved.reach(place(i), right)).collect();
        let level = |i: usize| {
            let run = &gaps[i..(i + RUN).min(gaps.len())];
            run.iter().copied().fold(f64::INFINITY, f64::min)
        };
        let begins = |&i: &usize| gaps[i].is_finite() && gaps[i] <= level(i) + 0.3;
        let i = (0..gaps.len()).find(begins).unwrap_or(gaps.len() - 1);
        let edge = level(i);
        let curb = place(i) + right * edge.min(FARTHEST);
        let spare = (edge - HALF - 0.05).clamp(0.0, ROOM);
        (curb, spare, most - i as f64 * STEP)
    }

    /// Room of a wheel at `p` near the corner, less what is enough there.
    fn room(&self, p: DVec2) -> Option<f64> {
        /// Meters into the corner over which [`ROOM`] comes to be demanded.
        const GROW: f64 = 3.0;
        let before = (self.from.0 - p).dot(self.from.1);
        let after = (p - self.to.0).dot(self.to.1);
        if before.max(after) >= Self::NEAR {
            return None;
        }
        let enough = |past: f64, s: f64, on: bool, spare: f64| {
            let k = ((s / STEP) as usize).saturating_sub(self.first);
            let lane = self.beside.get(k).filter(|_| on && past > 0.0);
            let into = (-past / GROW).clamp(0.0, 1.0);
            lane.map_or(ROOM, |&g| g).min(spare + (ROOM - spare) * into)
        };
        let (s, e) = (self.along[0] - before, self.along[1] + after);
        let old = enough(before, s, s <= self.turn[0], self.spare[0]);
        let new = enough(after, e, e >= self.turn[1], self.spare[1]);
        Some(self.paved.gap(p) - old.min(new))
    }
}

/// Meters from a path to the left.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    /// Edge of the bus's lane.
    pub lane: f64,
    /// Curb of a median.
    pub all: f64,
    /// Edge of the last lane which leads the same way, or of a center turn lane:
    /// the place beside the path, and the way of the road there.
    pub edge: (DVec2, DVec2),
    /// Whether the road is a ramp or a slip lane.
    pub link: bool,
}

/// The room at `p`, where a path goes toward `dir` along a road whose lanes move
/// aside by `drift`.  With `mirrored`, `p` and `dir` lie in the mirror image, as
/// [`redraw_left`] needs them.
pub fn room(
    road: &Edge,
    drift: &Drift,
    forward: bool,
    p: DVec2,
    dir: DVec2,
    mirrored: bool,
) -> Room {
    /// Meters over which the way of a lane is taken.
    const AROUND: f64 = 2.0;
    let e = &road.attr;
    let cum = geom::cumulative(&road.pts);
    let flip = |p: DVec2| if mirrored { mirror(p) } else { p };
    let near = road.pts.windows(2).zip(&cum).map(|(w, from)| {
        let (a, b) = (flip(w[0]), flip(w[1]));
        let (d, t) = geom::seg_dist(p, a, b);
        (d, a.lerp(b, t), b - a, from + t * (b - a).length())
    });
    let (_, middle, way, s) = near
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((0.0, p, dir, 0.0));
    let way = if forward { way } else { -way }.normalize_or(dir);
    // Meters right of the middle, as the bus goes.
    let at = -dir.perp_dot(p - middle);
    let lanes = e.lanes.iter().enumerate().map(|(i, l)| {
        let o = f64::from(e.lane_offset(i)) + drift.lane(i, s);
        let o = if forward == mirrored { -o } else { o };
        (o, at - o + f64::from(l.width) / 2.0, l)
    });
    let own = (0..e.lanes.len())
        .zip(lanes.clone())
        .min_by(|(_, a), (_, b)| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()));
    let lane = own.map_or(1.8, |(_, l)| l.1);
    let way = own.map_or(way, |(i, _)| {
        let aside = drift.lane(i, s + AROUND) - drift.lane(i, s - AROUND);
        let slant = (aside / (2.0 * AROUND)).atan();
        DVec2::from_angle(if mirrored { slant } else { -slant }).rotate(way)
    });
    let median = lanes
        .clone()
        .filter(|(_, edge, l)| l.kind == LaneKind::Median && *edge > lane)
        .map(|(_, edge, l)| edge - f64::from(l.width));
    let all = median.fold(f64::INFINITY, f64::min);
    let same = lanes
        .filter(|(.., l)| match l.kind {
            LaneKind::CenterTurn => true,
            LaneKind::Median => false,
            _ => l.forward == forward,
        })
        .map(|l| l.1)
        .fold(lane, f64::max);
    let same = same.min(all.max(lane));
    Room {
        lane,
        all,
        edge: (middle + left(way) * (same - at), way),
        link: e.link,
    }
}

/// What became of a right turn.
#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    pub at: DVec2,
    /// Least room between a rear wheel and the curb as drawn before, where the
    /// curb is known.
    pub before: Option<f64>,
    pub done: Done,
}

impl Outcome {
    /// Meters by which a right wheel still runs over the curb.
    pub fn over(&self) -> Option<f64> {
        let room = match self.done {
            Done::Drawn { room, .. } => room,
            Done::Fits | Done::Left(_) => self.before?,
        };
        (room < -OVER).then_some(-room)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Done {
    /// The turn left enough room already.
    Fits,
    /// The least room now, and the [`Way`]'s `wide`, `against`, and `beyond`.
    Drawn {
        room: f64,
        wide: [f64; 2],
        against: [f64; 2],
        beyond: f64,
    },
    Left(Left),
}

/// Why a turn stays as drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// The road is not known here.
    Unknown,
    /// A stop or another corner follows, or comes before, too closely.
    Short,
    /// No way around the corner fits.
    Tight,
    /// The only ways which fit cross the far curb of the new street.
    Narrow,
}

/// A way around a corner, along the front axle.
struct Way {
    cost: f64,
    front: Vec<DVec2>,
    /// Places of `front` which the path needs.  The rest is the old path.
    count: usize,
    /// Where `front` begins and ends along the old path.
    ends: (f64, f64),
    /// The place of `front` from which the bus swings into the new street.
    split: usize,
    /// On the old street and on the new one: meters past the left edge of the
    /// lane, and past the last lane which leads the same way.
    wide: [f64; 2],
    against: [f64; 2],
    /// Meters past the far curb.
    beyond: f64,
}

impl Way {
    /// `front`, and the old path on which the bus comes there.
    fn driven(&self, line: &Line) -> Vec<DVec2> {
        const BEFORE: f64 = 20.0;
        let from = self.ends.0;
        let mut all = line.places((from - BEFORE).max(0.0), from - 0.5 * STEP);
        all.extend(&self.front);
        all
    }
}

/// Redraws the right turns of `path` for all of `buses`.  `stops` lie along the
/// path.  `room` and `paved` give the room and the pavement at a place along the
/// path, where a road is known; `paved` also takes the meters to cover.  `island`
/// gives the curb to the left of the slip lanes between two places.
pub fn redraw(
    path: &mut Path,
    buses: &[Bus],
    stops: &[f64],
    room: impl Fn(f64) -> Option<Room>,
    paved: impl Fn(f64, f64) -> Option<Paved>,
    island: impl Fn(f64, f64) -> Vec<DVec2>,
) -> (Vec<Swing>, Vec<Outcome>) {
    around_corners(path, buses, stops, room, paved, island, None)
}

/// Redraws the left turns of `path` which [`left_over`] found at `places`.  `room`
/// takes the mirror image of the path, and the rest is as in [`redraw`].
pub fn redraw_left(
    path: &mut Path,
    places: &[DVec2],
    buses: &[Bus],
    stops: &[f64],
    room: impl Fn(f64) -> Option<Room>,
    paved: impl Fn(f64, f64) -> Option<Paved>,
) {
    let flip = |path: &mut Path| path.pts.iter_mut().for_each(|p| p.y = -p.y);
    flip(path);
    let paved = |s: f64, reach: f64| Some(paved(s, reach)?.mirrored());
    let places: Vec<DVec2> = places.iter().map(|&p| mirror(p)).collect();
    let none = |_, _| vec![];
    around_corners(path, buses, stops, room, paved, none, Some(&places));
    flip(path);
}

/// The mirror image in which left turns are right turns.
pub fn mirror(p: DVec2) -> DVec2 {
    DVec2::new(p.x, -p.y)
}

/// Does the work of [`redraw`].  With `places`, the path is a mirror image, where
/// the lanes to the right belong to oncoming traffic, and only turns there count.
fn around_corners(
    path: &mut Path,
    buses: &[Bus],
    stops: &[f64],
    room: impl Fn(f64) -> Option<Room>,
    paved: impl Fn(f64, f64) -> Option<Paved>,
    island: impl Fn(f64, f64) -> Vec<DVec2>,
    places: Option<&[DVec2]>,
) -> (Vec<Swing>, Vec<Outcome>) {
    let flat: Vec<DVec2> = path.pts.iter().map(|p| p.truncate()).collect();
    let line = Line::new(&flat, &path.dist);
    let mut outcomes = Vec::new();
    let mut parts: Vec<Part> = Vec::new();
    let turns = line.right_turns().into_iter();
    let least = |c: &Curb, places: &[DVec2]| {
        let gaps = buses.iter().map(|b| least_gap(c, b, places));
        gaps.fold(f64::INFINITY, f64::min)
    };
    let heading = |s: f64| line.heading[(s / STEP) as usize];
    let turns: Vec<(Turn, Option<Curb>, Option<f64>)> = turns
        .filter(|t| {
            let at = line.at(t.apex).0;
            places.is_none_or(|p| p.iter().any(|p| p.distance(at) < 1.0))
        })
        .filter_map(|t| {
            let t = line.without_curve(t, &room);
            let t = line.in_lane(line.along_street(t, &room), &room);
            let reach = 60.0 + (t.apex - t.start).max(t.end - t.apex);
            let curb = paved(t.apex, reach).map(|p| Curb::new(p, &line, &t));
            let old = line.places(t.start - 10.0, t.end + 20.0);
            let before = curb.as_ref().map(|c| least(c, &old));
            let counts = places.is_none() && heading(t.start) - heading(t.end) >= TURN;
            (counts || before.is_some_and(|b| b < -OVER)).then_some((t, curb, before))
        })
        .collect();
    let whole = line.cum[line.cum.len() - 1];
    for (i, (turn, curb, before)) in turns.iter().enumerate() {
        let (curb, before) = (curb.as_ref(), *before);
        let at = line.at(turn.apex).0;
        let island = island(turn.start - 40.0, turn.end + 40.0);
        let old = line.places(turn.start - 10.0, turn.end + 20.0);
        let bend = line.bend(turn, &room);
        // Two turns in a row share the road between them.
        let from = parts.last().map_or(0.0, |p| p.1);
        let to = turns.get(i + 1).map_or(whole, |(next, ..)| {
            let gap = next.start - turn.end;
            turn.end + (gap / 2.0).max(gap - 20.0)
        });
        let way = |turn: &Turn, strict: Strict| {
            let curb = curb.ok_or(Left::Unknown)?;
            let ends = [(turn.start - 1.0, -2.0), (turn.end + 1.0, 2.0)];
            let [Some(old), Some(new)] = ends.map(|(s, step)| line.beside(s, step, &room)) else {
                return Err(Left::Unknown);
            };
            // A bus stands along the curb at a stop.
            let last = stops.iter().rev().find(|&&s| s < turn.apex);
            let next = stops.iter().find(|&&s| s >= turn.apex);
            let base = buses.iter().map(|b| b.base).fold(0.0, f64::max);
            let circle = |b: &Bus| if strict.gentle { b.radius } else { b.tight };
            let radius = buses.iter().map(circle).fold(0.0, f64::max);
            let mut limits = limits(&line, turn, &room, [&old, &new]);
            for (limit, room) in limits.iter_mut().zip([&old, &new]) {
                if !line.follows(room) {
                    limit.clear();
                }
            }
            let corner = Corner {
                line: &line,
                turn,
                curb,
                buses,
                limits,
                island: &island,
                bend: bend.as_ref(),
                rooms: [old.1, new.1],
                free: (last.map_or(from, |s| from.max(s + 1.0)), to),
                stop: next.copied().unwrap_or(f64::INFINITY),
                most: before.map_or(0.0, |b| -b).min(FAR),
                base,
                tightest: (radius * radius - base * base).sqrt(),
                mirrored: places.is_some(),
            };
            corner.around(strict)
        };
        let next = line.next_lane(turn);
        let mut found: Result<Part, Left> = Err(Left::Short);
        let mut fits = false;
        let steered = steers(buses, &old);
        for strict in Strict::ALL {
            // The wheels stay off the curb even if the bus has to cross into the
            // lanes of oncoming traffic.
            if found.is_ok() && (strict.far || !strict.front || strict.least == Least::Last) {
                break;
            }
            let stays = curb.is_some_and(|c| clears(c, buses, &old, strict));
            fits = steered && stays;
            if fits {
                break;
            }
            let mut now = way(turn, strict);
            if let (Err(_), Some(next)) = (&now, &next) {
                now = way(next, strict).or(now);
            }
            let cost = |p: &Result<Part, Left>| p.as_ref().map_or(f64::INFINITY, |p| p.3.cost);
            if found.is_err() || cost(&now) < cost(&found) {
                found = now;
            }
            if let Ok(p) = &found {
                let swerves = strict.gentle && p.3.wide[0] > SWERVE;
                let again = swerves || crossed(p) >= AGAINST;
                fits = stays && !strict.gentle && crossed(p) > TOO_FAR;
                if fits || !again {
                    break;
                }
            }
        }
        let done = match found {
            _ if fits => Done::Fits,
            Ok(p) if parts.last().is_none_or(|q| q.1 < p.0) => {
                let done = Done::Drawn {
                    room: curb.map_or(0.0, |c| least(c, &p.3.driven(&line))),
                    wide: p.3.wide,
                    against: p.3.against,
                    beyond: p.3.beyond,
                };
                parts.push(p);
                done
            }
            Ok(_) => Done::Left(Left::Short),
            Err(why) => Done::Left(why),
        };
        outcomes.push(Outcome { at, before, done });
    }
    let swings = splice(path, &parts);
    (swings, outcomes)
}

/// The left turns of `path` in which a wheel on the left runs more than [`OVER`]
/// meters past the edge of the pavement, and how far.
pub fn left_over(
    path: &Path,
    buses: &[Bus],
    paved: impl Fn(f64, f64) -> Option<Paved>,
) -> Vec<(DVec2, f64)> {
    /// Meters before and after the turn.
    const AROUND: f64 = 6.0;
    let flat: Vec<DVec2> = path.pts.iter().map(|p| mirror(p.truncate())).collect();
    let line = Line::new(&flat, &path.dist);
    let over = |t: Turn| {
        let paved = paved(t.apex, AROUND + 20.0 + (t.end - t.start))?;
        let front = line.places(t.start - AROUND, t.end + AROUND);
        let wheels = buses.iter().flat_map(|b| right_wheels(b, &front));
        let past = wheels.flatten().map(|w| -paved.gap(mirror(w)));
        let most = past.fold(0.0, f64::max);
        (most > OVER).then(|| (mirror(line.at(t.apex).0), most))
    };
    line.right_turns().into_iter().filter_map(over).collect()
}

/// A path as evenly spaced places.
struct Line<'a> {
    p: &'a [DVec2],
    cum: &'a [f64],
    /// Heading every [`STEP`], without jumps.
    heading: Vec<f64>,
}

struct Turn {
    start: f64,
    apex: f64,
    end: f64,
    /// The bus's lane every [`STEP`] past `start`, where the path leaves that
    /// lane early or the road bends.
    lane: Vec<DVec2>,
    /// Meters along the path and `lane` to `from`.
    meets: f64,
    /// A place on the straight road before the turn, and the way there.
    from: (DVec2, DVec2),
    to: (DVec2, DVec2),
    /// Meters of straight road on both sides.
    straight: [f64; 2],
}

impl<'a> Line<'a> {
    fn new(p: &'a [DVec2], cum: &'a [f64]) -> Self {
        let count = (cum[cum.len() - 1] / STEP) as usize + 1;
        let place = |i: usize| i as f64 * STEP;
        let mut heading: Vec<f64> = Vec::with_capacity(count);
        for i in 0..count {
            let a = point_at(p, cum, (place(i) - 1.0).max(0.0)).0;
            let b = point_at(p, cum, place(i) + 1.0).0;
            let d = b - a;
            heading.push(match heading.last() {
                Some(&h) => h + DVec2::from_angle(h).angle_to(d.normalize_or(DVec2::from_angle(h))),
                None => d.to_angle(),
            });
        }
        Self { p, cum, heading }
    }

    fn at(&self, s: f64) -> (DVec2, DVec2) {
        point_at(self.p, self.cum, s)
    }

    /// The room at `s`, or farther on by `step` where the road at `s` leads aside,
    /// e.g., to where a divided street begins, and the place of that room.
    fn beside(&self, s: f64, step: f64, room: impl Fn(f64) -> Option<Room>) -> Option<(f64, Room)> {
        let first = room(s)?;
        let places = (0..16).map(|i| s + step * f64::from(i));
        let mut rooms = places.filter_map(|at| Some((at, room(at)?)));
        rooms.find(|r| self.follows(r)).or(Some((s, first)))
    }

    /// Whether the path goes the same way as the road beside.
    fn follows(&self, (at, room): &(f64, Room)) -> bool {
        self.at(*at).1.angle_to(room.edge.1).abs() < ASIDE
    }

    fn places(&self, from: f64, to: f64) -> Vec<DVec2> {
        let end = self.cum[self.cum.len() - 1];
        let count = ((to - from) / STEP) as usize;
        (0..=count)
            .map(|i| from + i as f64 * STEP)
            .filter(|s| (0.0..=end).contains(s))
            .map(|s| self.at(s).0)
            .collect()
    }

    /// Meters among `places` until the road leaves the heading `along`.
    fn straight(&self, places: impl Iterator<Item = usize>, along: f64) -> f64 {
        const REACH: usize = (32.0 / STEP) as usize;
        let straight = places
            .take(REACH)
            .take_while(|&k| (self.heading[k] - along).abs() < AGREE);
        straight.count() as f64 * STEP
    }

    /// The place at `at`, and the mean way of the road before or after.
    fn mean(&self, at: usize, back: bool) -> (DVec2, DVec2) {
        let far = if back {
            at.saturating_sub(12)
        } else {
            (at + 12).min(self.heading.len() - 1)
        };
        let s = at as f64 * STEP;
        let (p, q) = (self.at(s).0, self.at(far as f64 * STEP).0);
        let d = if back { p - q } else { q - p };
        (p, d.normalize_or(DVec2::from_angle(self.heading[at])))
    }

    /// The same turn straight into the lane farther left to which the path
    /// changes soon after.
    fn next_lane(&self, turn: &Turn) -> Option<Turn> {
        const SOON: usize = (45.0 / STEP) as usize;
        const SETTLED: f64 = 6.0;
        let h = &self.heading;
        let end = (turn.end / STEP) as usize;
        let agrees = |k: usize| (h[k] - h[end]).abs() < AGREE;
        let last = (end + SOON).min(h.len());
        let leaves = (end..last).find(|&k| !agrees(k))?;
        let settled = |&k: &usize| self.straight(k..h.len(), h[end]) >= SETTLED;
        let at = (leaves..last).find(settled)?;
        let to = self.mean(at, false);
        let aside = turn.to.1.perp_dot(to.0 - turn.to.0);
        (1.5..8.0).contains(&aside).then(|| Turn {
            end: at as f64 * STEP,
            to,
            straight: [turn.straight[0], self.straight(at..h.len(), h[at])],
            lane: turn.lane.clone(),
            ..*turn
        })
    }

    /// The same turn onto the way of the new street, where the path runs on at a
    /// slant, e.g., to a stop at the curb.
    fn along_street(&self, turn: Turn, room: impl Fn(f64) -> Option<Room>) -> Turn {
        const SLANT: f64 = 0.03;
        /// Meters around the end of the turn.
        const NEAR: i32 = 12;
        let way = |i: i32| Some(room(turn.end + f64::from(i))?.edge.1);
        let ways = (-NEAR..=NEAR).filter_map(way);
        let mut ways: Vec<f64> = ways.map(|w| turn.to.1.angle_to(w)).collect();
        ways.retain(|a| a.abs() < ASIDE);
        ways.sort_by(f64::total_cmp);
        let slant = ways.get(ways.len() / 2).filter(|a| a.abs() > SLANT);
        let way = slant.map_or(turn.to.1, |&a| DVec2::from_angle(a).rotate(turn.to.1));
        Turn {
            to: (turn.to.0, way),
            ..turn
        }
    }

    /// The same turn from the lane as the road goes, where the straight line on
    /// from the start of the turn would lead out of that lane.
    fn in_lane(&self, turn: Turn, room: impl Fn(f64) -> Option<Room>) -> Turn {
        /// Meters beside the lane.
        const ASTRAY: f64 = 1.0;
        /// Radians by which a road bends before it counts as the turn itself, or
        /// as a piece which leads aside to where a divided street begins.
        const BEND: f64 = 0.3;
        const MEAN: usize = (6.0 / STEP) as usize;
        /// Where a street gets another lane, the middle lies askew for a while.
        const TAPER: usize = (12.0 / STEP) as usize;
        let (start, from) = turn.from;
        let count = ((turn.apex - turn.start) / STEP) as usize;
        let way = |i: usize| Some(room(turn.start + i as f64 * STEP)?.edge.1);
        let ways: Vec<f64> = (0..count)
            .map_while(|i| Some(from.angle_to(way(i)?)))
            .collect();
        let bends = |a: &f64| a.abs().max((a - ways[0]).abs()) > BEND;
        let count = ways.iter().position(bends).unwrap_or(ways.len());
        let mut lane = vec![start];
        let mut last = from;
        for i in 1..count {
            let mut near = ways[i.saturating_sub(TAPER)..(i + TAPER + 1).min(count)].to_vec();
            near.sort_by(f64::total_cmp);
            last = DVec2::from_angle(near[near.len() / 2]).rotate(from);
            lane.push(lane[i - 1] + last * STEP);
        }
        let end = lane[lane.len() - 1];
        if lane.len() <= MEAN || (end - start).dot(left(from)).abs() < ASTRAY {
            return turn;
        }
        let way = (end - lane[lane.len() - 1 - MEAN]).normalize_or(from);
        // In a slip lane, the road itself turns.
        if way.angle_to(last).abs() > AGREE / 2.0 {
            return turn;
        }
        Turn {
            meets: turn.start + (lane.len() - 1) as f64 * STEP,
            from: (end, way),
            lane,
            ..turn
        }
    }

    /// The line beside oncoming traffic where the turn is only a bend of the
    /// street, and the meters between that line and the bus's lane.
    fn bend(&self, turn: &Turn, room: impl Fn(f64) -> Option<Room>) -> Option<(Vec<DVec2>, f64)> {
        /// Radians between the path and the pieces of a street which bends.
        const PIECES: f64 = 0.5;
        let along = |s: f64| {
            let r = room(s)?;
            let (p, d) = self.at(s);
            let (edge, way) = r.edge;
            let same = !r.link && d.angle_to(way).abs() < PIECES;
            same.then(|| (edge, (edge - p).dot(left(way)) - r.lane))
        };
        let count = ((turn.end - turn.start) / STEP) as i32;
        let place = |i: i32| turn.start + f64::from(i) * STEP;
        let within: Option<Vec<_>> = (0..=count).map(|i| along(place(i))).collect();
        let far = (APPROACH / STEP) as i32;
        let before = (1..=far).map_while(|i| along(place(-i)));
        let mut all: Vec<_> = before.collect();
        all.reverse();
        all.extend(within?);
        all.extend((1..=far).map_while(|i| along(place(count + i))));
        let beside = all.iter().map(|a| a.1).fold(f64::INFINITY, f64::min);
        Some((all.into_iter().map(|a| a.0).collect(), beside.max(0.0)))
    }

    fn right_turns(&self) -> Vec<Turn> {
        // Radians per step below which a road counts as straight.
        const BEND: f64 = 0.012 * STEP;
        let h = &self.heading;
        let bend = |i: usize| h[i + 1] - h[i];
        let mut out = Vec::new();
        let mut i = 0;
        while i + 1 < h.len() {
            if bend(i) > -BEND {
                i += 1;
                continue;
            }
            let start = i;
            let mut end = i;
            // A short straight piece does not end a turn.
            while let Some(next) = (end + 1..(end + 7).min(h.len() - 1)).find(|&k| bend(k) < -BEND)
            {
                end = next;
            }
            i = end + 1;
            if h[start] - h[end + 1] < SLIGHT {
                continue;
            }
            out.push(self.turn(start, end + 1));
        }
        out
    }

    fn turn(&self, start: usize, end: usize) -> Turn {
        let h = &self.heading;
        let half = (h[start] + h[end]) / 2.0;
        let apex = (start..end).find(|&k| h[k] < half).unwrap_or(start);
        Turn {
            start: start as f64 * STEP,
            lane: vec![],
            meets: start as f64 * STEP,
            apex: apex as f64 * STEP,
            end: end as f64 * STEP,
            from: self.mean(start, true),
            to: self.mean(end, false),
            straight: [
                self.straight((0..start).rev(), h[start]),
                self.straight(end..h.len(), h[end]),
            ],
        }
    }

    /// The same turn without the curve behind, where the new street itself bends
    /// on to the right.
    fn without_curve(&self, turn: Turn, room: impl Fn(f64) -> Option<Room>) -> Turn {
        const CURVE: f64 = 0.35;
        const ALONG: f64 = 0.12;
        let h = &self.heading;
        let [start, end] = [turn.start, turn.end].map(|s| (s / STEP) as usize);
        let on_street = |k: usize| {
            room(k as f64 * STEP).is_some_and(|r| {
                !r.link && DVec2::from_angle(h[k]).angle_to(r.edge.1).abs() < ALONG
            })
        };
        let corner = (start..end).rfind(|&k| !on_street(k)).map(|k| k + 1);
        match corner {
            Some(k) if h[k] - h[end] > CURVE && h[start] - h[k] >= SLIGHT => self.turn(start, k),
            _ => turn,
        }
    }
}

/// Follows the front axle with the axles behind, and returns the places of the
/// right front wheel, and of the right wheels behind.
fn right_wheels(bus: &Bus, front: &[DVec2]) -> [Vec<DVec2>; 2] {
    let Some(way) = front.get(..2).map(|p| (p[1] - p[0]).normalize_or_zero()) else {
        return Default::default();
    };
    let mut axle = front[0] - way * bus.base;
    let mut last = bus.trailer.map(|(joint, base)| axle - way * (joint + base));
    let mut first = Vec::with_capacity(front.len());
    let mut wheels = Vec::with_capacity(2 * front.len());
    for &f in front {
        let d = (f - axle).normalize_or(way);
        axle = f - d * bus.base;
        // The front swings toward the curb as the bus straightens.
        first.push(f - left(d) * HALF);
        wheels.push(axle - left(d) * HALF);
        if let (Some(rear), Some((joint, base))) = (&mut last, bus.trailer) {
            let pin = axle - d * joint;
            let d = (pin - *rear).normalize_or(way);
            *rear = pin - d * base;
            wheels.push(*rear - left(d) * HALF);
        }
    }
    [first, wheels]
}

/// The least room of a right wheel near the corner.
fn least_gap(curb: &Curb, bus: &Bus, front: &[DVec2]) -> f64 {
    let wheels = right_wheels(bus, front).into_iter().flatten();
    let near = wheels.filter(|&w| curb.room(w).is_some());
    near.map(|w| curb.paved.gap(w))
        .fold(f64::INFINITY, f64::min)
}

/// The least room of a right rear wheel in the corner itself, or 0 without a
/// corner.
fn corner_gap(curb: &Curb, bus: &Bus, front: &[DVec2]) -> f64 {
    const NEAR: f64 = 3.0;
    let inside = |&w: &DVec2| {
        (curb.from.0 - w).dot(curb.from.1) < NEAR && (w - curb.to.0).dot(curb.to.1) < NEAR
    };
    let [_, wheels] = right_wheels(bus, front);
    let wheels = wheels.into_iter().filter(inside);
    wheels
        .map(|w| curb.paved.gap(w))
        .reduce(f64::min)
        .unwrap_or(0.0)
}

/// Room which the right wheels need.
#[derive(Clone, Copy, PartialEq)]
enum Least {
    /// [`ROOM`], or what a narrow lane leaves.
    Full,
    /// The 6 inches of RTD's guide where that is less.
    Guide,
    /// [`LAST`] less than `Full`, which may be over the curb.
    Last,
}

/// How strictly the right wheels have to stay off the curb.
#[derive(Clone, Copy)]
struct Strict {
    /// Whether the front wheel counts.
    front: bool,
    least: Least,
    /// Whether the bus steers no more than usual.
    gentle: bool,
    /// Whether the front may pass the far curb a little.
    far: bool,
}

impl Strict {
    /// Strictest first.
    const ALL: [Self; 8] = [
        Self::new(true, Least::Full, true),
        Self::new(true, Least::Full, false),
        Self::new(true, Least::Guide, false),
        Self::new(true, Least::Last, false),
        Self::new(false, Least::Full, false),
        Self::new(false, Least::Last, false),
        Self {
            far: true,
            ..Self::new(true, Least::Full, false)
        },
        Self {
            far: true,
            ..Self::new(false, Least::Last, false)
        },
    ];

    const fn new(front: bool, least: Least, gentle: bool) -> Self {
        Self {
            front,
            least,
            gentle,
            far: false,
        }
    }
}

/// Whether the right wheels of all buses have enough room.
fn clears(curb: &Curb, buses: &[Bus], front: &[DVec2], strict: Strict) -> bool {
    let enough = |w: &DVec2| {
        curb.room(*w).is_none_or(|room| match strict.least {
            Least::Full => room >= 0.0,
            Least::Guide => room >= 0.0 || curb.paved.gap(*w) >= ROOM - LAST,
            Least::Last => room >= -LAST,
        })
    };
    buses.iter().all(|b| {
        let [first, wheels] = right_wheels(b, front);
        (!strict.front || first.iter().all(enough)) && wheels.iter().all(enough)
    })
}

/// Whether all buses can steer along the places of the front axle.
fn steers(buses: &[Bus], front: &[DVec2]) -> bool {
    let Some(way) = front.get(..2).map(|p| (p[1] - p[0]).normalize_or_zero()) else {
        return true;
    };
    buses.iter().all(|b| {
        let mut axle = front[0] - way * b.base;
        front.windows(5).all(|w| {
            let d = (w[2] - axle).normalize_or(way);
            axle = w[2] - d * b.base;
            d.angle_to(w[4] - w[0]).abs() <= LOCK
        })
    })
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Lines along the roads before and after a turn, beyond which traffic comes the
/// other way.
fn limits(
    line: &Line,
    turn: &Turn,
    room: impl Fn(f64) -> Option<Room>,
    [(before_at, old), (after_at, new)]: [&(f64, Room); 2],
) -> [Vec<DVec2>; 2] {
    /// Meters by which the lines go on straight through the intersection.
    const ON: f64 = 60.0;
    /// Meters which a bus in its lane may reach over the line.
    const OVER: f64 = 0.5;
    let along = |from: f64, step: f64, to: f64| {
        (1..=18)
            .map(move |i| from + step * f64::from(i))
            .take_while(move |s| (*s - to) * step < 0.0)
    };
    // The path may turn into another street soon.
    let edges = |from: f64, step: f64, to: f64, mut way: DVec2| {
        let edges = along(from, step, to).filter_map(|s| Some((s, room(s)?.edge)));
        let same = edges.take_while(move |(s, (edge, d))| {
            let turned = way.angle_to(*d).abs();
            way = *d;
            // The path may cross the line itself, for a left turn.
            let past = (line.at(*s).0 - *edge).dot(left(*d)) + HALF;
            turned < ASIDE && (*s < turn.end || past < OVER)
        });
        same.map(|e| e.1.0).collect::<Vec<_>>()
    };
    let mut before = vec![];
    match &turn.lane[..] {
        [] => before.push(old.edge.0 + old.edge.1 * ON),
        lane => {
            let aside = left(turn.from.1) * (old.edge.0 - lane[0]).dot(left(old.edge.1));
            before.push(turn.from.0 + turn.from.1 * ON + aside);
            before.extend(lane.iter().rev().step_by(4).map(|p| p + aside));
        }
    }
    before.push(old.edge.0);
    before.extend(edges(*before_at, -2.0, 0.0, old.edge.1));
    before.reverse();
    let toward = along(*after_at, -2.0, turn.apex).filter_map(|s| Some(room(s)?.edge));
    let mut after = vec![new.edge.0];
    after.extend(
        toward
            .take_while(|e| new.edge.1.angle_to(e.1).abs() < AGREE)
            .map(|e| e.0),
    );
    after.push(after[after.len() - 1] - new.edge.1 * ON);
    after.reverse();
    after.extend(edges(*after_at, 2.0, f64::INFINITY, new.edge.1));
    [before, after]
}

/// Meters from a line to `p`, positive on the left.  Past the ends of the line,
/// `p` counts as far on the right.
fn past_line(line: &[DVec2], p: DVec2) -> f64 {
    let near = line
        .windows(2)
        .filter(|w| w[0].distance_squared(w[1]) > 1e-4)
        .map(|w| (geom::seg_dist(p, w[0], w[1]), w))
        .min_by(|a, b| a.0.0.total_cmp(&b.0.0));
    let ends = [line.first(), line.last()];
    near.filter(|((_, t), w)| !ends.contains(&Some(&w[0].lerp(w[1], *t))))
        .map_or(f64::NEG_INFINITY, |((d, _), w)| {
            d.copysign((w[1] - w[0]).perp_dot(p - w[0]))
        })
}

type Part = (f64, f64, Vec<(f64, DVec2)>, Way);

/// Meters into the lanes of oncoming traffic.
fn crossed(part: &Part) -> f64 {
    part.3.against[0].max(part.3.against[1])
}

/// A right turn to redraw.
struct Corner<'a> {
    line: &'a Line<'a>,
    turn: &'a Turn,
    curb: &'a Curb,
    buses: &'a [Bus],
    /// Before the turn and after.
    rooms: [Room; 2],
    /// Where the lanes of oncoming traffic begin, before the turn and after.
    /// Before the turn, only places left of the bus's lane count, since the path
    /// may bend away from the line.
    limits: [Vec<DVec2>; 2],
    /// Curb to the left of the slip lane in which the bus turns.
    island: &'a [DVec2],
    /// See [`Line::bend`].
    bend: Option<&'a (Vec<DVec2>, f64)>,
    /// Where the front axle may leave the old path, and has to be back.
    free: (f64, f64),
    /// The next stop along the path.
    stop: f64,
    /// Most meters past the far curb where a bus has no other way.
    most: f64,
    /// Meters between the axles of the longest bus.
    base: f64,
    /// Tightest circle of that bus's rear axle.
    tightest: f64,
    /// See [`around_corners`].
    mirrored: bool,
}

impl Corner<'_> {
    /// Finds a way which leaves the wheels enough room.
    fn around(&self, strict: Strict) -> Result<Part, Left> {
        /// Meters over which a bus goes straight along the curb before a stop,
        /// and the cost of having fewer.  With less than 0, the bus stands at a
        /// slight angle, up to 0.8 m off the curb.
        const STRAIGHT: [(f64, f64); 6] = [
            (14.0, 0.0),
            (7.0, 0.5),
            (3.0, 1.0),
            (0.0, 1.5),
            (-4.0, 3.0),
            (-8.0, 5.0),
        ];
        /// RTD's guide asks for 6 inches from the curb.  We assume that an
        /// operator gives that up rather than go this far into the lanes of
        /// oncoming traffic.
        const ANGLED: f64 = 1.0;
        /// Room beside the rear wheels in the corner, beyond which cars and
        /// bicycles squeeze in.
        const SNUG: f64 = 1.0;
        let mut best: Option<(f64, Way)> = None;
        let mut why = Left::Short;
        let near = self.stop < self.turn.end + 60.0;
        for &(straight, more) in &STRAIGHT[..if near { STRAIGHT.len() } else { 1 }] {
            let across = best.as_ref().map(|b| b.1.against[0].max(b.1.against[1]));
            let enough = if straight < 0.0 { ANGLED } else { AGAINST };
            if across.is_some_and(|a| a < enough) {
                break;
            }
            let (ways, beyond) = self.ways(self.stop - straight + 2.0, strict.least != Least::Full);
            if ways.is_empty() && beyond.is_empty() {
                continue;
            }
            let fits = |w: &Way| clears(self.curb, self.buses, &w.driven(self.line), strict);
            for way in ways {
                let bound = best.as_ref().map_or(f64::INFINITY, |b| b.0);
                let cost = way.cost + more;
                if cost >= bound {
                    break;
                }
                if !fits(&way) {
                    continue;
                }
                let gaps = self
                    .buses
                    .iter()
                    .map(|b| corner_gap(self.curb, b, &way.front));
                let gap = gaps.fold(0.0, f64::max);
                let cost = cost + 2.0 * (gap - SNUG).max(0.0);
                if cost < bound {
                    best = Some((cost, way));
                }
            }
            if best.is_some() {
                continue;
            }
            if let Some(way) = beyond.into_iter().find(fits) {
                if strict.far && way.beyond < self.most {
                    return Ok(self.part(way));
                }
                why = Left::Narrow;
            } else if why != Left::Narrow {
                why = Left::Tight;
            }
        }
        best.map(|(_, way)| self.part(way)).ok_or(why)
    }

    fn part(&self, way: Way) -> Part {
        let (from, to) = way.ends;
        let front = &way.front[..way.count];
        let cum = geom::cumulative(front);
        let total = cum[front.len() - 1];
        let points = front.iter().zip(&cum).map(|(p, c)| {
            let old = from + (to - from) * c / total;
            // The lanes may bend a little where the new line begins and ends.
            let blend = ease(c.min(total - c) / 6.0);
            (old, self.line.at(old).0.lerp(*p, blend))
        });
        (from, to, points.collect(), way)
    }

    /// Ways which bring the bus back to the old path at `end`, cheapest first,
    /// and those which cross the far curb, by how far.  The `tight` ones move
    /// aside on fewer meters.
    fn ways(&self, end: f64, tight: bool) -> (Vec<Way>, Vec<Way>) {
        /// Cost of each meter to the outside of the old turn.
        const STRAY: f64 = 4.0;
        /// Most meters to the outside of an old left turn.
        const FARTHEST_OUT: f64 = 4.0;
        let Self { turn, base, .. } = *self;
        let ((p0, d0), (p1, d1)) = (turn.from, turn.to);
        let bend = d0.perp_dot(d1).atan2(d0.dot(d1)).abs();
        let cross = d0.perp_dot(d1);
        let (begin, end) = (self.free.0 - base, end.min(self.free.1));
        // An axle which is `off` the path follows the front axle, `front` off the
        // path.  Were the rear to lead the way back, the front would swing past.
        let behind = |off: f64, front: f64| off + (front - off) * (STEP / base);
        let mut all = Vec::new();
        let old = self.line.places(turn.start - 10.0, turn.end + 10.0);
        // Rear axle: along the old street, around the arc, and along the new
        // street, where the arc moves to the left by `a` and `b`.  The rear may
        // run closer to the curb of the new street, which keeps the front in the
        // lane.
        for wider in [0.0, 2.5, 5.5, 9.5] {
            let r = self.tightest + wider;
            // The arc of a turn back would begin far away.
            if bend > 2.6 {
                break;
            }
            let cut = r * (bend / 2.0).tan();
            // A tight circle leaves the path of the old turn on the outside.
            let sec = 1.0 / (bend / 2.0).cos();
            let usual = if self.mirrored { 2.0 } else { 0.5 + 3.3 * sec };
            for (a, b) in (0..=7).flat_map(|a| (-5..=8).map(move |b| (f64::from(a), f64::from(b))))
            {
                let (a, b) = (a * 0.5, b * 0.5);
                if self.mirrored && b < 0.0 {
                    continue;
                }
                let (q0, q1) = (p0 + left(d0) * a, p1 + left(d1) * b);
                let corner = q0 + d0 * ((q1 - q0).perp_dot(d1) / cross);
                let (enter, leave) = (corner - d0 * cut, corner + d1 * cut);
                let center = enter - left(d0) * r;
                let out = DVec2::from_angle(-bend / 2.0).rotate(left(d0));
                let stray = past_line(&old, center + out * r.hypot(base));
                if self.mirrored && stray > FARTHEST_OUT {
                    continue;
                }
                let s0 = turn.meets + (enter - p0).dot(d0);
                let s1 = turn.end + (leave - p1).dot(d1);
                let lead = (s0 - begin).min(APPROACH);
                let tail = (end - s1).min(APPROACH + base);
                let need = |shift: f64| match (shift != 0.0, tight) {
                    (true, false) => 8.0 + 4.0 * shift.abs(),
                    (true, true) => 5.0 + 2.5 * shift.abs(),
                    (false, false) => 6.0,
                    (false, true) => 3.0,
                };
                if lead < need(a) || tail < need(b) + base {
                    continue;
                }
                // Move aside after the last bend, where the road is long enough.
                let straight = s0 - (turn.start - turn.straight[0]);
                let lead = lead.min(straight.max(need(a)));
                // The new line leaves the old path before the lane does.
                let back = if turn.lane.is_empty() {
                    lead
                } else {
                    lead.max(s0 - turn.start + base + 6.0)
                };
                if s0 - back < begin {
                    continue;
                }
                let count = |d: f64| (d / STEP).ceil() as i32;
                let back = count(back);
                let mut rear: Vec<DVec2> = Vec::new();
                let (p, side) = self.street(s0, true);
                let off = (enter - p).dot(side);
                for k in (1..=back).rev() {
                    let u = f64::from(k) * STEP;
                    let (p, side) = self.street(s0 - u, true);
                    let gone = ease((u - 2.0) / (lead - 4.0).max(2.0));
                    rear.push(p + side * (off * (1.0 - gone)));
                }
                let steps = count(bend * r).max(1);
                for k in 0..=steps {
                    let turned = -bend * f64::from(k) / f64::from(steps);
                    rear.push(center + DVec2::from_angle(turned).rotate(left(d0)) * r);
                }
                let (p, side) = self.street(s1, false);
                let first = (leave - p).dot(side);
                let mut off = first;
                for k in 1..=count(tail) {
                    let v = f64::from(k) * STEP;
                    let (p, side) = self.street(s1 + v, false);
                    let gone = ease((v - 2.0) / (tail - base - 4.0).max(2.0));
                    off = behind(off, first * (1.0 - gone));
                    rear.push(p + side * off);
                }
                let rear = soften(&rear, 4);
                if !self.sharp(&rear) {
                    // The front axle is back by the end of the ease.
                    let count = rear.len() - (base / STEP) as usize;
                    let ends = |first: DVec2, last: DVec2| {
                        let from = if turn.lane.is_empty() {
                            self.along(first, true)
                        } else {
                            s0 - f64::from(back) * STEP + base
                        };
                        (from, self.along(last, false))
                    };
                    let more = 0.2 * (a + b.abs()) + STRAY * (stray - usual).max(0.0);
                    all.push(self.judge(&rear, more, count, ends));
                }
            }
        }
        // Around a bend or in a slip lane, the rear axle follows the old path.
        let whole = self.line.cum[self.line.cum.len() - 1] - base;
        let first = (turn.start - APPROACH + base).max(begin).max(0.0);
        let last = (turn.end + APPROACH).min(end).min(whole + base) - base;
        let fits = turn.start - first >= 4.0 && last - turn.end >= 4.0;
        let least = if self.mirrored { 0 } else { -3 };
        for out in if fits { least..5 } else { 0..0 } {
            let out = 0.5 * f64::from(out);
            let count = ((last - first) / STEP) as i32;
            let mut off = 0.0;
            let place = |k: i32| {
                let s = first + f64::from(k) * STEP;
                let (p, d) = self.line.at(s);
                let into = out * ease((s - first) / (turn.start - first));
                off = if s < turn.end {
                    into
                } else {
                    behind(off, out * ease((last - s) / (last - turn.end)))
                };
                p + left(d) * off
            };
            let rear: Vec<DVec2> = (0..=count).map(place).collect();
            let rear = soften(&rear, 6);
            if rear.len() > 20 && !self.sharp(&rear) {
                let ends = |_, _| (first + base, last + base);
                all.push(self.judge(&rear, 0.5 + 0.4 * out.abs(), rear.len(), ends));
            }
        }
        all.sort_by(|a, b| a.1.cost.total_cmp(&b.1.cost));
        let (mut beyond, ways): (Vec<_>, Vec<_>) = all.into_iter().partition(|w| w.0);
        beyond.sort_by(|a, b| a.1.beyond.total_cmp(&b.1.beyond));
        let only = |ways: Vec<(bool, Way)>| ways.into_iter().map(|w| w.1).collect();
        (only(ways), only(beyond))
    }

    /// Meters along the path to the place beside `p`, as [`Self::street`] counts
    /// on the old street or on the new one.
    fn along(&self, p: DVec2, old: bool) -> f64 {
        let ((from, way), limit) = if old {
            (self.turn.from, self.turn.meets)
        } else {
            (self.turn.to, self.turn.end)
        };
        let whole = self.line.cum[self.line.cum.len() - 1];
        let mut s = limit + (p - from).dot(way);
        // Where the street curves, a straight line on would count too few meters.
        for _ in 0..8 {
            if (s > limit) == old {
                break;
            }
            let (q, side) = self.street(s, old);
            let more = -side.perp_dot(p - q);
            s = (s + more).min(whole);
            if more.abs() < 0.05 {
                break;
            }
        }
        s
    }

    /// A place on the old street, or on the new one, and the way to the left
    /// there: along the old path, and straight on inside the corner.
    fn street(&self, s: f64, old: bool) -> (DVec2, DVec2) {
        let turn = self.turn;
        let ((p, d), limit) = if old {
            (turn.from, turn.meets)
        } else {
            (turn.to, turn.end)
        };
        if (s > limit) == old {
            return (p + d * (s - limit), left(d));
        }
        if old && s > turn.start {
            let k = (((s - turn.start) / STEP) as usize).min(turn.lane.len() - 2);
            let (a, b) = (turn.lane[k], turn.lane[k + 1]);
            let into = (s - turn.start) / STEP - k as f64;
            return (a.lerp(b, into), left((b - a).normalize()));
        }
        let k = ((s / STEP).max(0.0) as usize).min(self.line.heading.len() - 1);
        let d = DVec2::from_angle(self.line.heading[k]);
        (self.line.at(s).0, left(d))
    }

    /// Whether a way bends more than the rear axle can.
    fn sharp(&self, rear: &[DVec2]) -> bool {
        rear.windows(5).any(|w| {
            let bend = (w[1] - w[0]).angle_to(w[4] - w[3]).abs();
            bend * self.tightest > 1.15 * 3.0 * STEP
        })
    }

    /// Judges a way of the rear axle, which costs `more` besides, and whose first
    /// `count` places are needed.  Returns also whether the bus crosses the far
    /// curb.
    fn judge(
        &self,
        rear: &[DVec2],
        more: f64,
        count: usize,
        ends: impl Fn(DVec2, DVec2) -> (f64, f64),
    ) -> (bool, Way) {
        /// Room of the front wheel at the far curb.
        const WHEEL: f64 = 0.15;
        /// Meters which the body may hang over the far curb.
        const HANG: f64 = 0.6;
        /// Cost of each meter beyond [`SWERVE`].
        const BRAKING: f64 = 10.0;
        /// Meters to the right of the old path.
        const ASTRAY: f64 = 0.6;
        let Self { curb, rooms, .. } = self;
        let ((_, d0), (p1, d1)) = (self.turn.from, self.turn.to);
        let n = rear.len();
        let ahead = |i: usize| (rear[(i + 1).min(n - 1)] - rear[i.saturating_sub(1)]).normalize();
        let front: Vec<DVec2> = (0..n).map(|i| rear[i] + ahead(i) * self.base).collect();
        let mut cost = [0.0_f64; 3];
        let (mut wide, mut against) = ([0.0_f64; 2], [0.0_f64; 2]);
        let (mut split, mut beyond) = (None, 0.0_f64);
        for (i, f) in front.iter().enumerate() {
            let d = ahead(i);
            let wheel = f + left(d) * HALF;
            let nose = wheel + d * OVERHANG;
            let mut far = |past: f64| beyond = beyond.max(past);
            far(past_line(self.island, wheel) + WHEEL);
            far(past_line(self.island, nose) - HANG);
            let past = (nose - curb.to.0).dot(d1);
            // The curb of the old street may open early, e.g., for another lane.
            let along = |p: DVec2| (nose - p).dot(d0);
            if let Some((line, beside)) = self.bend {
                let k = usize::from(along(curb.from.0) >= 0.0);
                split = split.or((k == 1).then_some(i));
                let other = past_line(line, nose);
                let over = other + beside;
                wide[k] = wide[k].max(over);
                against[k] = against[k].max(other);
                cost[2] = cost[2].max(over + 10.0 * other.max(0.0));
                far(WHEEL - curb.paved.gap(wheel));
                far(-HANG - curb.paved.gap(nose));
                continue;
            }
            if along(curb.from.0) < 0.0 || along(curb.to.0) < -STOP_LINE {
                let (p, side) = self.street(self.along(nose, true), true);
                let off = (nose - p).dot(side);
                let over = off - rooms[0].lane;
                let other = past_line(&self.limits[0], nose).min(over);
                wide[0] = wide[0].max(over);
                against[0] = against[0].max(other);
                cost[0] = cost[0].max(over + 8.0 * other.max(0.0));
                // A one-way street has a curb there, e.g., before a roundabout.
                if over > 0.0 {
                    far(WHEEL - curb.paved.gap(wheel));
                    far(-HANG - curb.paved.gap(nose));
                }
                continue;
            }
            split = split.or(Some(i));
            far(WHEEL - curb.paved.gap(wheel));
            far(-HANG - curb.paved.gap(nose));
            if past > 0.0 {
                let (p, side) = self.street(self.along(nose, false), false);
                let off = (nose - p).dot(side);
                let over = off - rooms[1].lane;
                let mut other = past_line(&self.limits[1], nose);
                if (nose - p1).dot(d1) > 0.0 {
                    // The path may turn left soon.
                    other = other.min(over);
                }
                wide[1] = wide[1].max(over);
                // Vehicles which come toward the junction stand behind the
                // stop line.
                let waiting = past > STOP_LINE;
                if waiting {
                    against[1] = against[1].max(other);
                }
                let (k, weight) = if waiting { (2, 10.0) } else { (1, 3.0) };
                cost[k] = cost[k].max(over + weight * other.max(0.0));
                far((wheel - p).dot(side) - rooms[1].all + WHEEL);
                // The old path may run over the curb itself, e.g., at a stop.
                if past > Curb::NEAR && off < HALF - ASTRAY {
                    far(-curb.paved.gap(f - left(d) * HALF));
                }
            }
        }
        // Into the lanes of oncoming traffic only where the corner leaves no
        // other way.
        let crosses = against.iter().any(|&a| a >= AGAINST);
        let crossing = if crosses { CROSSING } else { 0.0 };
        let swerve = BRAKING * (wide[0] - SWERVE).max(0.0);
        let way = Way {
            cost: 2.0 * cost[0] + swerve + cost[1] + cost[2] + more + crossing,
            ends: ends(front[0], front[count - 1]),
            split: split.unwrap_or(n / 2).min(count - 1),
            front,
            count,
            wide,
            against,
            beyond,
        };
        (beyond > 0.0, way)
    }
}

fn soften(p: &[DVec2], reach: usize) -> Vec<DVec2> {
    let n = p.len();
    (0..n)
        .map(|i| {
            let k = reach.min(i).min(n - 1 - i);
            p[i - k..=i + k].iter().sum::<DVec2>() / (2 * k + 1) as f64
        })
        .collect()
}

/// Puts the new turns into the path.
fn splice(path: &mut Path, parts: &[Part]) -> Vec<Swing> {
    let mut swings = Vec::new();
    if parts.is_empty() {
        return swings;
    }
    let heights: Vec<f64> = path.pts.iter().map(|p| p.z).collect();
    let mut points: Vec<(f64, DVec3)> = Vec::new();
    let mut marks: Vec<(usize, usize, f64, bool)> = Vec::new();
    let mut rest = path
        .dist
        .iter()
        .copied()
        .zip(path.pts.iter().copied())
        .peekable();
    for (from, to, new, way) in parts {
        while let Some(p) = rest.next_if(|p| p.0 < from - 0.2) {
            points.push(p);
        }
        while rest.next_if(|p| p.0 <= to + 0.2).is_some() {}
        let start = points.len();
        let z = |s: f64| lerp_at(&path.dist, &heights, s);
        points.extend(new.iter().map(|&(s, p)| (s, p.extend(z(s)))));
        let ends = [start, start + way.split, points.len() - 1];
        for k in 0..2 {
            let oncoming = way.against[k] >= AGAINST;
            marks.push((ends[k], ends[k + 1], way.wide[k], oncoming));
        }
    }
    points.extend(rest);
    let (old, pts): (Vec<f64>, Vec<DVec3>) = points.into_iter().unzip();
    let flat: Vec<DVec2> = pts.iter().map(|p| p.truncate()).collect();
    let dist = geom::cumulative(&flat);
    for l in &mut path.legs {
        l.1 = lerp_at(&old, &dist, l.1);
        l.2 = lerp_at(&old, &dist, l.2);
    }
    swings.extend(marks.into_iter().map(|(a, b, wide, oncoming)| Swing {
        start: dist[a] as f32,
        end: dist[b] as f32,
        left: wide as f32,
        oncoming,
    }));
    (path.pts, path.dist) = (pts, dist);
    swings
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;

    /// North along `x = 0`, and then east along `y = 0`, on the lanes' centers,
    /// with a curb `beside` meters to the right.  The path has the radius `r`,
    /// and the curb `radius`.
    fn street(r: f64, radius: f64, beside: f64) -> (Path, Vec<Vec<DVec2>>) {
        let mut p: Vec<DVec2> = (0..40)
            .map(|i| DVec2::new(0.0, -93.0 + 2.0 * f64::from(i)))
            .take_while(|p| p.y < -r)
            .collect();
        p.extend((0..=20).map(|i| {
            let a = std::f64::consts::FRAC_PI_2 * f64::from(i) / 20.0;
            DVec2::new(r - r * a.cos(), -r + r * a.sin())
        }));
        p.extend((1..40).map(|i| DVec2::new(r + 2.0 * f64::from(i), 0.0)));
        let dist = geom::cumulative(&p);
        let total = dist[dist.len() - 1];
        let path = Path {
            pts: p.iter().map(|p| p.extend(0.0)).collect(),
            dist,
            legs: vec![(0, 0.0, total)],
        };
        let rect = |a: [f64; 2], b: [f64; 2]| {
            let p = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]];
            p.map(DVec2::from).to_vec()
        };
        let c = DVec2::new(beside, -beside);
        let center = c + DVec2::new(radius, -radius);
        let mut corner = vec![c + DVec2::new(-0.5, 0.5)];
        corner.extend((0..=8).map(|i| {
            let a = std::f64::consts::FRAC_PI_2 * f64::from(i) / 8.0;
            center + DVec2::new(-a.cos(), a.sin()) * radius
        }));
        let north = rect([-6.0, -110.0], [beside, 7.0]);
        let east = rect([-60.0, -beside], [110.0, 7.0]);
        (path, vec![north, east, corner])
    }

    /// The room on both streets, `same` meters of which lead the bus's way.
    fn lanes(s: f64, same: f64) -> Room {
        let edge = if s < 90.0 {
            (DVec2::new(-same, s - 93.0), DVec2::Y)
        } else {
            (DVec2::new(s - 87.4, same), DVec2::X)
        };
        Room {
            lane: 1.8,
            all: 9.0,
            edge,
            link: false,
        }
    }

    fn paved(outlines: &[Vec<DVec2>]) -> Paved {
        Paved::new(DVec2::ZERO, 200.0, outlines.iter().cloned())
    }

    fn clearance(path: &Path, outlines: &[Vec<DVec2>], bus: &Bus) -> f64 {
        let flat: Vec<DVec2> = path.pts.iter().map(|p| p.truncate()).collect();
        let line = Line::new(&flat, &path.dist);
        let front = line.places(20.0, path.dist[path.dist.len() - 1] - 10.0);
        let paved = paved(outlines);
        let wheels = right_wheels(bus, &front).into_iter().flatten();
        let gaps = wheels.map(|w| paved.gap(w));
        gaps.fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn every_bus_clears_the_curb() {
        // Beside oncoming traffic, the bus passes the curb more closely.
        let one_way = [(2.0, 12.0, ROOM), (1.6, 12.0, ROOM)];
        let both_ways = [(2.0, 5.4, ROOM - LAST), (1.6, 5.4, ROOM - LAST)];
        for (beside, same, least) in one_way.into_iter().chain(both_ways) {
            let (mut path, outlines) = street(13.0, 4.6, beside);
            let all = [FORTY_FOOT, COACH, ARTICULATED];
            assert!(all.iter().any(|b| clearance(&path, &outlines, b) < 0.0));
            let room = |s| Some(lanes(s, same));
            let (swings, seen) = redraw(
                &mut path,
                &all,
                &[],
                room,
                |_, _| Some(paved(&outlines)),
                |_, _| vec![],
            );
            assert!(matches!(
                seen[..],
                [Outcome {
                    done: Done::Drawn { .. },
                    ..
                }]
            ));
            for b in &all {
                let gap = clearance(&path, &outlines, b);
                assert!(
                    gap > least.min(beside - HALF) - 0.1,
                    "{gap} {beside} {same}"
                );
            }
            let [old, new] = swings[..] else {
                panic!("{swings:?}");
            };
            assert!(old.end == new.start, "{swings:?}");
        }
    }

    #[test]
    fn a_wide_bend_stays_a_wide_bend() {
        const R: f64 = 60.0;
        let (mut path, outlines) = street(R, R - 1.7, 1.7);
        let (_, seen) = redraw(
            &mut path,
            &[FORTY_FOOT],
            &[],
            |s| {
                Some(Room {
                    link: true,
                    ..lanes(s, 12.0)
                })
            },
            |_, _| Some(paved(&outlines)),
            |_, _| vec![],
        );
        assert!(matches!(seen[0].done, Done::Drawn { .. }), "{seen:?}");
        let center = DVec2::new(R, -R);
        let bend = path.pts.iter().filter(|p| p.x < R && p.y > -R);
        let out = bend.map(|p| p.truncate().distance(center));
        assert!(out.fold(0.0, f64::max) < R + 3.0);
    }

    #[test]
    fn a_wide_left_turn_runs_over_the_curb() {
        let over = |r: f64| {
            let (mut path, mut outlines) = street(r, 5.0, 2.0);
            path.pts.iter_mut().for_each(|p| p.x = -p.x);
            outlines.iter_mut().flatten().for_each(|p| p.x = -p.x);
            left_over(&path, &[FORTY_FOOT], |_, _| Some(paved(&outlines)))
        };
        let turns = over(28.0);
        let [(at, meters)] = turns[..] else {
            panic!("{turns:?}");
        };
        assert!(at.x < 0.0 && at.y < 0.0, "{at}");
        assert!(meters > 5.0, "{meters}");
        assert!(over(28.0)[0].1 > over(13.0)[0].1 + 3.0);
    }

    #[test]
    fn a_left_turn_goes_around_the_curb() {
        let (mut path, mut outlines) = street(13.0, 5.0, 2.0);
        path.pts.iter_mut().for_each(|p| p.x = -p.x);
        outlines.iter_mut().flatten().for_each(|p| p.x = -p.x);
        let paved = |_: f64, _: f64| Some(paved(&outlines));
        // The mirror image is the street turned by half a circle.
        let room = |s| {
            let r = lanes(s, 5.4);
            let edge = (-r.edge.0, -r.edge.1);
            Some(Room { edge, ..r })
        };
        let bus = [FORTY_FOOT];
        let places: Vec<DVec2> = left_over(&path, &bus, paved).iter().map(|o| o.0).collect();
        assert_eq!(places.len(), 1);
        redraw_left(&mut path, &places, &bus, &[], room, paved);
        assert!(left_over(&path, &bus, paved).is_empty());
    }

    #[test]
    fn a_narrow_street_lets_the_bus_pass_the_far_curb_a_little() {
        let mut passed = 0;
        for width in [5.0, 4.5, 4.0, 3.5, 3.0, 2.5] {
            let (mut path, mut outlines) = street(13.0, 4.6, 1.6);
            for p in outlines.iter_mut().flatten() {
                p.y = p.y.min(width);
            }
            let room = |s| {
                Some(Room {
                    all: width,
                    ..lanes(s, 1.8)
                })
            };
            let (_, seen) = redraw(
                &mut path,
                &[FORTY_FOOT],
                &[],
                room,
                |_, _| Some(paved(&outlines)),
                |_, _| vec![],
            );
            let saved = -seen[0].before.unwrap();
            if let Done::Drawn { beyond, .. } = seen[0].done {
                assert!(beyond < saved.min(FAR), "{beyond} {saved} {width}");
                passed += usize::from(beyond > 0.0);
            }
        }
        assert!(passed > 0);
    }

    #[test]
    fn the_bus_stays_right_of_an_island_before_the_corner() {
        let mut drawn = 0;
        for width in [2.0, 2.4, 2.8, 3.2, 3.6] {
            let (mut path, mut outlines) = street(13.0, 4.6, 2.0);
            for p in &mut outlines[0] {
                p.x = p.x.max(-width);
            }
            let (_, seen) = redraw(
                &mut path,
                &[FORTY_FOOT],
                &[],
                |s| Some(lanes(s, 1.8)),
                |_, _| Some(paved(&outlines)),
                |_, _| vec![],
            );
            if matches!(seen[0].done, Done::Drawn { beyond, .. } if beyond <= 0.0) {
                let before = path.pts.iter().filter(|p| p.y < -6.0);
                let wheel = before.map(|p| p.x - HALF).fold(0.0, f64::min);
                assert!(wheel > -width, "{wheel} {width}");
                drawn += 1;
            }
        }
        assert!(drawn > 0);
    }

    #[test]
    fn a_stop_right_after_the_corner_keeps_the_turn() {
        let (mut path, outlines) = street(13.0, 4.6, 2.0);
        let stop = 92.0;
        let room = |s| Some(lanes(s, 1.8));
        let before = path.pts.clone();
        let (_, seen) = redraw(
            &mut path,
            &[FORTY_FOOT],
            &[stop],
            room,
            |_, _| Some(paved(&outlines)),
            |_, _| vec![],
        );
        assert!(matches!(seen[0].done, Done::Left(Left::Short)));
        assert_eq!(path.pts, before);
    }

    #[test]
    fn a_crossing_shows_where_the_path_runs_on_to_the_curb() {
        const SLANT: f64 = 0.14;
        const R: f64 = 13.0;
        const SAME: f64 = 1.8;
        let (_, outlines) = street(R, 4.6, 3.4);
        let mut p: Vec<DVec2> = (0..40)
            .map(|i| DVec2::new(0.0, -93.0 + 2.0 * f64::from(i)))
            .collect();
        let turned = std::f64::consts::FRAC_PI_2 + SLANT;
        p.extend((0..=40).map(|i| {
            let a = turned * f64::from(i) / 40.0;
            DVec2::new(R - R * a.cos(), -R + R * a.sin())
        }));
        let on = DVec2::from_angle(-SLANT);
        let end = p[p.len() - 1];
        p.extend((1..=5).map(|i| end + on * 2.0 * f64::from(i)));
        let end = p[p.len() - 1];
        p.extend((1..30).map(|i| end + DVec2::X * 2.0 * f64::from(i)));
        let dist = geom::cumulative(&p);
        let total = dist[dist.len() - 1];
        let mut path = Path {
            pts: p.iter().map(|p| p.extend(0.0)).collect(),
            dist: dist.clone(),
            legs: vec![(0, 0.0, total)],
        };
        let room = |s: f64| {
            let at = point_at(&p, &dist, s).0;
            let mut room = lanes(s, SAME);
            if s >= 90.0 {
                room.edge.0.x = at.x;
                room.lane = SAME - at.y;
            }
            Some(room)
        };
        let paved = |_, _| Some(paved(&outlines));
        let (_, seen) = redraw(&mut path, &[COACH], &[], room, paved, |_, _| vec![]);
        let Done::Drawn { against, .. } = seen[0].done else {
            panic!("{seen:?}");
        };
        let flat: Vec<DVec2> = path.pts.iter().map(|p| p.truncate()).collect();
        let front = Line::new(&flat, &path.dist).places(20.0, 130.0);
        let mut axle = front[0] - DVec2::Y * COACH.base;
        let noses = front.iter().map(|f| {
            let d = (f - axle).normalize();
            axle = f - d * COACH.base;
            f + d * OVERHANG + left(d) * HALF
        });
        let beyond = noses.filter(|n| n.x > 3.4 + 4.6 + STOP_LINE + 1.0);
        let across = beyond.map(|n| n.y - SAME).fold(0.0, f64::max);
        assert!((against[1] - across).abs() < 0.4, "{against:?} {across}");
    }

    #[test]
    fn a_path_which_no_bus_can_steer_is_drawn_again() {
        let (mut path, outlines) = street(8.0, 24.0, 2.4);
        assert!(clearance(&path, &outlines, &COACH) > ROOM);
        let front = |path: &Path| {
            let flat: Vec<DVec2> = path.pts.iter().map(|p| p.truncate()).collect();
            Line::new(&flat, &path.dist).places(20.0, 150.0)
        };
        assert!(!steers(&[COACH], &front(&path)));
        let room = |s| Some(lanes(s, 5.4));
        redraw(
            &mut path,
            &[COACH],
            &[],
            room,
            |_, _| Some(paved(&outlines)),
            |_, _| vec![],
        );
        assert!(steers(&[COACH], &front(&path)));
    }

    #[test]
    fn a_bus_keeps_the_lane_where_the_road_bends_before_the_turn() {
        const LEAN: f64 = 0.157;
        const BEND: f64 = 50.0;
        let (_, outlines) = street(13.0, 4.6, 2.0);
        let way = DVec2::new(-LEAN.sin(), LEAN.cos());
        let r = BEND / (1.0 + LEAN.sin());
        let bend = DVec2::new(0.0, -BEND);
        let center = bend + DVec2::new(LEAN.cos(), LEAN.sin()) * r;
        let turned = std::f64::consts::FRAC_PI_2 + LEAN;
        let mut p: Vec<DVec2> = (1..=23)
            .rev()
            .map(|i| bend - way * 2.0 * f64::from(i))
            .collect();
        p.extend((0..=60).map(|i| {
            let a = std::f64::consts::PI + LEAN - turned * f64::from(i) / 60.0;
            center + DVec2::from_angle(a) * r
        }));
        p.extend((1..30).map(|i| DVec2::new(center.x + 2.0 * f64::from(i), 0.0)));
        let dist = geom::cumulative(&p);
        let total = dist[dist.len() - 1];
        let mut path = Path {
            pts: p.iter().map(|p| p.extend(0.0)).collect(),
            dist,
            legs: vec![(0, 0.0, total)],
        };
        let room = |s: f64| {
            let edge = match s - 46.0 {
                s if s < 0.0 => (bend + way * s + left(way) * 5.4, way),
                s if s < BEND => (DVec2::new(-5.4, s - BEND), DVec2::Y),
                s => (DVec2::new(s - BEND, 5.4), DVec2::X),
            };
            Some(Room {
                lane: 1.8,
                all: 9.0,
                edge,
                link: false,
            })
        };
        let paved = |_, _| Some(paved(&outlines));
        let (_, seen) = redraw(&mut path, &[FORTY_FOOT], &[], room, paved, |_, _| vec![]);
        assert!(matches!(seen[0].done, Done::Drawn { .. }), "{seen:?}");
        let before = path.pts.iter().filter(|p| (-BEND..-5.0).contains(&p.y));
        let aside = before.map(|p| -p.x).fold(0.0, f64::max);
        assert!(aside < 3.0, "{aside}");
    }

    #[test]
    fn a_bus_which_swings_wide_in_a_bend_counts_as_in_the_way() {
        const R: f64 = 13.0;
        const HALF_LANE: f64 = 2.0;
        // North, around to the right, and east, `out` to the left of the path.
        let along = |out: f64| {
            let mut p: Vec<DVec2> = (-30..0)
                .map(|i| DVec2::new(-out, 2.0 * f64::from(i)))
                .collect();
            p.extend((0..=40).map(|i| {
                let a = FRAC_PI_2 * f64::from(i) / 40.0;
                DVec2::new(R, 0.0) + DVec2::new(-a.cos(), a.sin()) * (R + out)
            }));
            p.extend((1..30).map(|i| DVec2::new(R + 2.0 * f64::from(i), R + out)));
            p
        };
        let p = along(0.0);
        let dist = geom::cumulative(&p);
        let total = dist[dist.len() - 1];
        let mut path = Path {
            pts: p.iter().map(|p| p.extend(0.0)).collect(),
            dist: dist.clone(),
            legs: vec![(0, 0.0, total)],
        };
        let room = |s: f64| {
            let (at, way) = point_at(&p, &dist, s);
            Some(Room {
                lane: HALF_LANE,
                all: 9.0,
                edge: (at + left(way) * HALF_LANE, way),
                link: false,
            })
        };
        let mut outline = along(3.0 * HALF_LANE);
        outline.extend(along(-HALF_LANE).into_iter().rev());
        let paved = |_, _| Some(paved(std::slice::from_ref(&outline)));
        let (_, seen) = redraw(&mut path, &[FORTY_FOOT], &[], room, paved, |_, _| vec![]);
        let Done::Drawn { against, .. } = seen[0].done else {
            panic!("{seen:?}");
        };
        // The rear follows a tighter circle than the front, so the front has to
        // leave the lane, but not by more than that.
        let most = against[0].max(against[1]);
        assert!((0.8..2.2).contains(&most), "{most}");
    }

    #[test]
    fn a_piece_of_road_which_leads_aside_does_not_move_the_bus() {
        let turn = |askew: bool| {
            let (mut path, outlines) = street(13.0, 4.6, 2.0);
            let room = |s: f64| {
                let mut room = lanes(s, 5.4);
                if askew && (72.0..90.0).contains(&s) {
                    room.edge.1 = DVec2::from_angle(0.45).rotate(DVec2::Y);
                    room.lane = 5.4;
                }
                Some(room)
            };
            let paved = |_, _| Some(paved(&outlines));
            redraw(&mut path, &[FORTY_FOOT], &[], room, paved, |_, _| vec![]);
            path.pts
        };
        // The room to the left ends elsewhere there, but the way in is the same.
        let before = |pts: Vec<DVec3>| {
            let near = pts.into_iter().filter(|p| p.y < -13.0);
            near.map(|p| -p.x).fold(0.0, f64::max)
        };
        let (even, aside) = (before(turn(false)), before(turn(true)));
        assert!((even - aside).abs() < 0.5, "{even} {aside}");
    }

    #[test]
    fn a_turn_ends_where_the_new_street_curves_on() {
        const R: f64 = 13.0;
        const CURVE: f64 = 80.0;
        let arc = |center: DVec2, r: f64, a: f64| center + DVec2::new(a.sin(), a.cos()) * r;
        let mut p: Vec<DVec2> = (0..24)
            .map(|i| DVec2::new(0.0, -R - 47.0 + 2.0 * f64::from(i)))
            .collect();
        p.extend((-20..0).map(|i| arc(DVec2::new(R, -R), R, FRAC_PI_2 * f64::from(i) / 20.0)));
        p.extend((0..60).map(|i| arc(DVec2::new(R, -CURVE), CURVE, 0.025 * f64::from(i))));
        let cum = geom::cumulative(&p);
        let corner = 47.0 + FRAC_PI_2 * R;
        let room = |s: f64| {
            let turned = ((s - corner) / CURVE).max(0.0);
            let way = if s < corner - R {
                DVec2::Y
            } else {
                DVec2::from_angle(-turned)
            };
            let (p, _) = point_at(&p, &cum, s);
            Some(Room {
                lane: 1.8,
                all: 9.0,
                edge: (p, way),
                link: false,
            })
        };
        let line = Line::new(&p, &cum);
        let turn = line.right_turns().remove(0);
        assert!(turn.end > corner + 50.0);
        let turn = line.without_curve(turn, room);
        assert!((turn.end - corner).abs() < 4.0, "{} {corner}", turn.end);
        assert!((turn.apex - corner + FRAC_PI_2 * R / 2.0).abs() < 4.0);
    }

    #[test]
    fn a_bus_never_turns_back_where_the_new_street_curves_left() {
        const CURVE: f64 = 14.0;
        let (straight, mut outlines) = street(13.0, 4.6, 2.0);
        let mut p: Vec<DVec2> = straight.pts.iter().map(|p| p.truncate()).collect();
        p.retain(|p| p.x < 25.0);
        p.push(DVec2::new(26.0, 0.0));
        let bend = geom::cumulative(&p)[p.len() - 1];
        let center = DVec2::new(26.0, CURVE);
        p.extend(
            (1..=40).map(|i| center + DVec2::from_angle(-FRAC_PI_2 + 0.07 * f64::from(i)) * CURVE),
        );
        outlines.push(
            [[8.0, -2.0], [60.0, -2.0], [60.0, 60.0], [8.0, 60.0]]
                .map(DVec2::from)
                .to_vec(),
        );
        let dist = geom::cumulative(&p);
        let total = dist[dist.len() - 1];
        let mut path = Path {
            pts: p.iter().map(|p| p.extend(0.0)).collect(),
            dist: dist.clone(),
            legs: vec![(0, 0.0, total)],
        };
        let room = |s: f64| {
            let way = DVec2::from_angle(((s - bend) / CURVE).max(0.0));
            let (at, _) = point_at(&p, &dist, s);
            let straight = lanes(s, 5.4);
            Some(if s > bend {
                Room {
                    edge: (at + left(way) * 5.4, way),
                    ..straight
                }
            } else {
                straight
            })
        };
        let paved = |_, _| Some(paved(&outlines));
        let (_, seen) = redraw(&mut path, &[FORTY_FOOT], &[], room, paved, |_, _| vec![]);
        assert!(matches!(seen[0].done, Done::Drawn { .. }), "{seen:?}");
        let flat: Vec<DVec2> = path.pts.iter().map(|p| p.truncate()).collect();
        let on = flat
            .windows(3)
            .all(|w| (w[1] - w[0]).dot(w[2] - w[1]) >= 0.0);
        assert!(on, "{flat:?}");
    }

    #[test]
    fn a_bus_stays_in_a_slip_lane() {
        const R: f64 = 20.0;
        let (mut path, outlines) = street(R, R - 1.9, 1.9);
        let center = DVec2::new(R, -R);
        let edge = R + 3.0;
        let island = |_, _| {
            let turned = (2..=18).map(|i| std::f64::consts::FRAC_PI_2 * f64::from(i) / 20.0);
            turned
                .map(|a| center + DVec2::new(-a.cos(), a.sin()) * edge)
                .collect()
        };
        let room = |s| Some(lanes(s, 5.4));
        let paved = |_, _| Some(paved(&outlines));
        let (_, seen) = redraw(&mut path, &[FORTY_FOOT], &[], room, paved, island);
        assert!(matches!(seen[0].done, Done::Drawn { .. }), "{seen:?}");
        let turning = path.pts.iter().map(|p| p.truncate() - center);
        let turning = turning.filter(|p| p.x < -5.0 && p.y > 5.0);
        let out = turning.map(|p| p.length()).fold(0.0, f64::max);
        assert!(out + HALF < edge, "{out}");
        assert!(clearance(&path, &outlines, &FORTY_FOOT) > ROOM - 0.1);
    }
}
