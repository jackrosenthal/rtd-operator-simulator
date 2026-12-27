//! People on foot: where they are, and how they cross streets.

use glam::{DVec2, DVec3};
use rand::RngExt;
use rand_pcg::Pcg32;
use rtd_core::world::{AreaKind, Control, EdgeIx, JunctionIx, NodeIx, RoadClass, RoadGraph};
use rtd_core::{assets, geo};
use rtd_world::surface::Ground;
use rtd_world::{ObstacleKind, World};
use rustc_hash::FxHashMap;
use serde::Deserialize;

use crate::DT;
use crate::course::Course;
use crate::geom::{Rect, xy};
use crate::signals::WalkSign;
use crate::space::{Body, Owner};
use crate::streets::{Hub, Road};
use crate::traffic::{Cause, PlayerKind, Traffic};
use crate::vehicle::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WalkerId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkerKind {
    Adult,
    Child,
    Student,
    OfficeWorker,
    ConstructionWorker,
    Jogger,
}

/// Who or what comes along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum With {
    Alone,
    Dog,
    Stroller,
    ManualWheelchair,
    PowerWheelchair,
    Cane,
    WhiteCane,
    Cup,
    Tote,
    Groceries,
    Cart,
}

/// What someone does on the way, or while standing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Nothing,
    Phone,
    /// With the people beside.
    Talk,
    Smoke,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gait {
    Walking,
    /// Stands at a curb to cross.
    Waiting,
    /// Is in the street.  `sign` is what the pedestrian signal showed when the
    /// person stepped off, when there is a signal.
    Crossing {
        sign: Option<WalkSign>,
    },
}

/// Someone on foot.  Riders at the player's stop are not among them.
#[derive(Clone, Debug)]
pub struct Walker {
    pub id: WalkerId,
    pub kind: WalkerKind,
    pub with: With,
    /// Seed for body and clothing.
    pub look: u32,
    /// On the ground.
    pub position: DVec3,
    /// Radians counterclockwise from east.
    pub heading: f64,
    /// Position and heading one step earlier.
    pub previous: (DVec3, f64),
    pub speed: f64,
    pub gait: Gait,
    pub doing: Doing,
    /// Rises from 0 when someone appears, and falls to 0 before leaving.
    pub presence: f64,
}

impl Walker {
    /// Blends between the last two steps; 1 is the current state.
    pub fn at(&self, blend: f64) -> (DVec3, f64) {
        let (p, h) = self.previous;
        let turn = (self.heading - h + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        (p.lerp(self.position, blend), h + turn * blend)
    }

    pub fn velocity(&self) -> DVec2 {
        DVec2::from_angle(self.heading) * self.speed
    }
}

/// People drawn to a place, e.g., before and after a game.
#[derive(Clone, Copy, Debug)]
pub struct Crowd {
    pub center: DVec2,
    /// Seconds on the clock of the service day.
    pub start: f64,
    pub end: f64,
    pub people: f64,
}

/// Where customers go in and out of a shop.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    /// On the floor, at the leaf.
    pub sill: DVec3,
    /// On the walk, past any steps.
    pub foot: DVec3,
    /// The way out, in radians counterclockwise from east.
    pub heading: f64,
    /// Opening and closing time in hours, past 24 after midnight.
    pub hours: [f64; 2],
    /// Customers smoke outside.
    pub smokers: bool,
}

impl Door {
    fn open(&self, time: f64) -> bool {
        let hour = (time / 3600.0).rem_euclid(24.0);
        let [from, to] = self.hours;
        [hour, hour + 24.0].iter().any(|h| (from..to).contains(h))
    }

    /// Past the leaf, where the wall hides people.
    fn inside(&self) -> DVec3 {
        self.sill - (DVec2::from_angle(self.heading) * 0.7).extend(0.0)
    }
}

/// Someone in the street or at a curb ahead of the player.
#[derive(Clone, Copy, Debug)]
pub struct PersonAhead {
    pub id: WalkerId,
    /// Meters along the player's way from the front bumper.
    pub distance: f64,
    /// Meters to the left of the player's way.
    pub left: f64,
    /// Leftward speed across the player's way, in m/s.
    pub drift: f64,
    pub gait: Gait,
}

/// A stretch of a path which lies in a street.
#[derive(Clone, Copy, Debug)]
struct Cross {
    from: f64,
    to: f64,
    /// The pedestrian signal, by intersection and arm.
    sign: Option<(JunctionIx, u8)>,
    /// A driveway or an alley.
    minor: bool,
    /// Away from any intersection or crosswalk.
    jay: bool,
}

/// Where a path ends for now.
#[derive(Clone, Copy, Debug)]
enum Tip {
    Foot {
        node: NodeIx,
        edge: EdgeIx,
    },
    /// Beside a road, on its left (1) or right (-1).
    Side {
        road: Road,
        side: f64,
    },
    End,
}

/// A stop on the way.
#[derive(Clone, Copy, Debug)]
struct Pause {
    /// Meters along the path.
    at: f64,
    seconds: f64,
    doing: Doing,
}

struct Mind {
    pause: Option<Pause>,
    /// Between these meters along the path, the feet follow the ground.  Steps
    /// of shops lie before and after.
    level: [f64; 2],
    /// While walking.
    habit: Doing,
    /// Until when to ignore cars which stand in the way.
    slips: f64,
    path: Vec<DVec3>,
    along: Vec<f64>,
    s: f64,
    tip: Tip,
    crosses: Vec<Cross>,
    pace: f64,
    /// Meters left of the path, now and wanted.
    aside: f64,
    keeps: f64,
    /// The same, usually and where the pavement is wide.
    usual: f64,
    roams: f64,
    /// Meters to the left to get around something, now and wanted.
    shift: f64,
    detour: f64,
    /// How far to the left of the path walls allow, from and to.
    room: [f64; 2],
    /// Crossings which start before this distance may begin.
    go: f64,
    rng: Pcg32,
    /// Seconds before stepping out in front of cars which can still stop.
    patience: f64,
    /// Crosses against the signal when the street is clear.
    bold: bool,
    /// Meters from the curb while waiting.
    back: f64,
    wait: f64,
    sign: Option<WalkSign>,
    /// Walks along with someone: the leader, and meters behind and beside.
    leader: Option<(WalkerId, f64, f64)>,
    leaving: bool,
}

#[derive(Deserialize)]
struct Campus {
    center: [f64; 2],
    radius: f64,
    people: f64,
    terms: Vec<[String; 2]>,
    mwf: Vec<f64>,
    tth: Vec<f64>,
}

/// More people than riders alone explain, on some days and hours.
#[derive(Deserialize)]
struct Season {
    center: [f64; 2],
    radius: f64,
    people: f64,
    /// First and last day within a year, as month and day.
    dates: [String; 2],
    hours: [f64; 2],
}

/// A line which people follow across a square without a mapped way.
#[derive(Deserialize)]
struct Shortcut {
    /// From out of sight behind a door, by way of the walk in front, to a
    /// footway.
    points: Vec<[f64; 2]>,
    /// The last point lies behind another door instead.
    #[serde(default)]
    through: bool,
    /// Meters which people keep to either side at most.
    spread: f64,
    /// First and last day of the season in which nobody goes there.
    shut: Option<[String; 2]>,
    /// The points on the ground, when the player is near.
    #[serde(skip)]
    way: Vec<DVec3>,
    /// Where the way meets a walk: the way, the side, and meters along.
    #[serde(skip)]
    joins: Option<(EdgeIx, f64, f64)>,
    #[serde(skip)]
    wanted: f64,
    /// When the next party comes out.
    #[serde(skip)]
    next: f64,
}

#[derive(Default, Deserialize)]
struct CrowdFile {
    campus: Vec<Campus>,
    season: Vec<Season>,
    shortcut: Vec<Shortcut>,
}

fn within(dates: &[String; 2], day: (i8, i8)) -> bool {
    let of = |s: &str| {
        let (m, d) = s.split_once('-').unwrap_or(("1", "1"));
        (m.parse().unwrap_or(1), d.parse().unwrap_or(1))
    };
    (of(&dates[0])..=of(&dates[1])).contains(&day)
}

/// A way for people on foot near the player.
struct Way {
    edge: EdgeIx,
    /// 0 for a footway, or the side of the street.
    side: f64,
    /// People at the hour's density.
    wanted: f64,
}

pub struct Walkers {
    pub list: Vec<Walker>,
    minds: Vec<Mind>,
    /// Meters to the curb where each present or next crossing ends, by the index
    /// which [`Owner::Walker`] held when everyone was laid out.
    pub(crate) to_curb: Vec<f64>,
    /// Footways and streets with sidewalks by cell.
    cells: FxHashMap<(i32, i32), Vec<EdgeIx>>,
    /// Transit riders per weekday near a place.
    activity: Vec<(DVec2, f64)>,
    campuses: Vec<Campus>,
    seasons: Vec<Season>,
    shortcuts: Vec<Shortcut>,
    pub crowds: Vec<Crowd>,
    ways: Vec<Way>,
    /// Shares of the people on a main street, for the ways seen so far.
    shares: FxHashMap<EdgeIx, f64>,
    doors: Vec<Door>,
    /// When the next customer may leave a shop.
    leaves: f64,
    surveyed: Option<(DVec2, f64)>,
    next: u32,
    pub ahead: Vec<PersonAhead>,
}

const CELL: f64 = 100.0;
/// Meters from the player within which people walk.
const RANGE: f64 = 165.0;
/// Nobody appears closer than this after the start.
const HIDDEN: f64 = 95.0;
/// Meters which people plan ahead.
const PLAN: f64 = 45.0;

fn cell(p: DVec2) -> (i32, i32) {
    let c = (p / CELL).floor();
    (c.x as i32, c.y as i32)
}

fn foot(c: RoadClass) -> bool {
    matches!(
        c,
        RoadClass::Footway | RoadClass::Pedestrian | RoadClass::Cycleway
    )
}

fn drivable(c: RoadClass) -> bool {
    !foot(c)
}

fn minor(c: RoadClass) -> bool {
    matches!(
        c,
        RoadClass::Service | RoadClass::Alley | RoadClass::ParkingAisle
    )
}

/// Where a vehicle is about to go.
struct Swath<'a> {
    course: &'a Course,
    x: f64,
    /// Meters which the vehicle now is to the left of the course.
    aside: f64,
    half: f64,
}

impl Swath<'_> {
    /// Whether the vehicle passes over or close to a place within `far` meters.
    fn covers(&self, q: DVec2, far: f64) -> bool {
        (0..=far as u32).any(|k| {
            let (c, along) = self.course.at(self.x + f64::from(k));
            let r = q - c.truncate();
            let room = self.half + 0.9;
            let across = self.aside.min(0.0) - room..=self.aside.max(0.0) + room;
            r.dot(along).abs() <= 1.0 && across.contains(&along.perp_dot(r))
        })
    }
}

/// People on foot by hour, relative to noon.  Assumed.
const WEEKDAY: [f64; 24] = [
    0.10, 0.07, 0.05, 0.03, 0.04, 0.12, 0.30, 0.60, 0.75, 0.60, 0.65, 0.90, 1.0, 0.95, 0.75, 0.80,
    0.95, 1.0, 0.80, 0.60, 0.45, 0.35, 0.25, 0.15,
];
const WEEKEND: [f64; 24] = [
    0.22, 0.20, 0.10, 0.04, 0.03, 0.05, 0.10, 0.20, 0.35, 0.50, 0.65, 0.80, 0.85, 0.85, 0.85, 0.80,
    0.75, 0.75, 0.70, 0.65, 0.55, 0.45, 0.38, 0.30,
];

impl Mind {
    /// Whether the walker is on a median, or between the two halves of a wide
    /// intersection.
    fn between_crossings(&self) -> bool {
        self.crosses
            .windows(2)
            .any(|c| c[0].to <= self.s && self.s < c[1].from && c[1].from - c[0].to < 8.0)
    }

    /// Whether the walker is away from the doors at the ends of the path.
    fn out_of_doors(&self) -> bool {
        (self.level[0]..self.level[1] - 1.5).contains(&self.s)
    }

    fn end(&self) -> f64 {
        self.along.last().copied().unwrap_or(0.0)
    }

    fn push(&mut self, p: DVec3) {
        let step = self
            .path
            .last()
            .map_or(0.0, |l| l.truncate().distance(p.truncate()));
        if self.path.is_empty() || step > 0.05 {
            self.along.push(self.end() + step);
            self.path.push(p);
        }
    }

    fn at(&self, s: f64) -> (DVec3, DVec2) {
        let n = self.path.len();
        if n < 2 {
            return (self.path.first().copied().unwrap_or_default(), DVec2::X);
        }
        let i = self.along.partition_point(|&d| d <= s).clamp(1, n - 1);
        let (a, b) = (self.path[i - 1], self.path[i]);
        let f = ((s - self.along[i - 1]) / (self.along[i] - self.along[i - 1])).clamp(0.0, 1.0);
        let t = (b - a).truncate().normalize_or(DVec2::X);
        (a.lerp(b, f), t)
    }

    /// Adds a crossing around the path's present end, or widens the last one.
    fn cross(&mut self, c: Cross) {
        if let Some(l) = self.crosses.last_mut()
            && c.from < l.to + 1.2
        {
            l.to = l.to.max(c.to);
            l.sign = l.sign.or(c.sign);
            l.minor &= c.minor;
            return;
        }
        self.crosses.push(c);
    }

    /// Forgets what lies behind.
    fn trim(&mut self) {
        if self.s < 40.0 {
            return;
        }
        let keep = self
            .along
            .partition_point(|&d| d < self.s - 10.0)
            .saturating_sub(1);
        if keep == 0 {
            return;
        }
        let base = self.along[keep];
        self.path.drain(..keep);
        self.along.drain(..keep);
        for d in &mut self.along {
            *d -= base;
        }
        self.s -= base;
        self.go -= base;
        if let Some(p) = &mut self.pause {
            p.at -= base;
        }
        self.level = self.level.map(|s| s - base);
        self.crosses.retain_mut(|c| {
            c.from -= base;
            c.to -= base;
            c.to > self.s - 5.0
        });
    }
}

impl Walkers {
    pub fn new(graph: &RoadGraph) -> Self {
        let mut cells: FxHashMap<(i32, i32), Vec<EdgeIx>> = FxHashMap::default();
        for (i, e) in graph.edges.iter().enumerate() {
            let walk = foot(e.class) || e.sidewalk_left || e.sidewalk_right;
            if !walk || e.tunnel && !foot(e.class) || e.points.len() < 2 {
                continue;
            }
            // Older packs hold a footway without a length or a position.
            if !e.points.iter().flatten().all(|v| v.is_finite()) {
                continue;
            }
            let mut last = None;
            for p in &e.points {
                let c = cell(xy(*p));
                if last != Some(c) {
                    let list = cells.entry(c).or_default();
                    if list.last() != Some(&EdgeIx(i as u32)) {
                        list.push(EdgeIx(i as u32));
                    }
                    last = Some(c);
                }
            }
        }
        let rows = include_str!("../../../assets/traffic/activity.csv");
        let activity = rows.lines().skip(1).filter_map(|l| {
            let f: Vec<f64> = l.split(',').filter_map(|v| v.parse().ok()).collect();
            let [lat, lon, riders] = f[..] else {
                return None;
            };
            Some((geo::project(lat, lon), riders))
        });
        let file: CrowdFile = assets::load("traffic/crowds.toml").unwrap_or_else(|e| {
            tracing::warn!("no campuses: {e:#}");
            CrowdFile::default()
        });
        let campuses = file.campus.into_iter().map(|c| {
            let p = geo::project(c.center[0], c.center[1]);
            Campus {
                center: p.to_array(),
                ..c
            }
        });
        let seasons = file.season.into_iter().map(|s| {
            let p = geo::project(s.center[0], s.center[1]);
            Season {
                center: p.to_array(),
                ..s
            }
        });
        let shortcuts = file.shortcut.into_iter().map(|c| Shortcut {
            points: (c.points.iter())
                .map(|p| geo::project(p[0], p[1]).to_array())
                .collect(),
            ..c
        });
        Self {
            list: vec![],
            minds: vec![],
            to_curb: vec![],
            cells,
            activity: activity.collect(),
            campuses: campuses.collect(),
            seasons: seasons.collect(),
            shortcuts: shortcuts.collect(),
            crowds: vec![],
            ways: vec![],
            shares: FxHashMap::default(),
            doors: vec![],
            leaves: f64::NEG_INFINITY,
            surveyed: None,
            next: 0,
            ahead: vec![],
        }
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.minds.clear();
        self.surveyed = None;
        self.leaves = f64::NEG_INFINITY;
        self.ahead.clear();
    }

    fn remove(&mut self, k: usize) {
        self.list.swap_remove(k);
        self.minds.swap_remove(k);
    }

    pub fn find(&self, id: WalkerId) -> Option<usize> {
        self.list.iter().position(|w| w.id == id)
    }
}

impl Traffic {
    /// People on foot, in no lasting order.
    pub fn walkers(&self) -> &[Walker] {
        &self.walkers.list
    }

    /// People in the street or about to cross, up to 60 m ahead of the
    /// player's bus, nearest first.
    pub fn people_ahead(&self) -> &[PersonAhead] {
        &self.walkers.ahead
    }

    /// Replaces the crowds of the day, e.g., around games and concerts.
    pub fn set_crowds(&mut self, crowds: Vec<Crowd>) {
        self.walkers.crowds = crowds;
        self.walkers.surveyed = None;
    }

    /// Replaces the doors of shops around the player.
    pub fn set_doors(&mut self, doors: impl Iterator<Item = Door>) {
        self.walkers.doors.clear();
        self.walkers.doors.extend(doors);
    }

    /// Takes over someone who leaves the player's vehicle or stop, and walks
    /// off.  Returns `None` where no walk is near.
    pub fn adopt(
        &mut self,
        world: &World,
        position: DVec3,
        kind: WalkerKind,
        with: With,
        look: u32,
    ) -> Option<WalkerId> {
        let hit = world.nearest_walk(position, 25.0)?;
        let mut rng = self.rng(("adopt", look, self.ticks));
        let mut mind = self.mind(&mut rng, kind, with);
        mind.push(position);
        let ahead = rng.random_bool(0.5);
        self.set_out(&mut mind, world, hit.edge, 0.0, hit.dist, ahead);
        let id = self.admit(world, mind, kind, with, look, 1.0);
        Some(id)
    }

    /// Removes someone at once, e.g., because a rider takes their place.
    pub fn dismiss(&mut self, id: WalkerId) {
        if let Some(k) = self.walkers.find(id) {
            self.walkers.remove(k);
        }
    }

    fn mind(&self, rng: &mut Pcg32, kind: WalkerKind, with: With) -> Mind {
        let pace: f64 = match (kind, with) {
            (_, With::Cane | With::WhiteCane) => rng.random_range(0.7..1.05),
            (_, With::ManualWheelchair) => rng.random_range(0.8..1.2),
            (_, With::PowerWheelchair) => rng.random_range(1.2..1.9),
            (_, With::Stroller | With::Dog) => rng.random_range(1.0..1.35),
            (WalkerKind::Jogger, _) => rng.random_range(2.3..3.4),
            (WalkerKind::Student | WalkerKind::OfficeWorker, _) => rng.random_range(1.25..1.7),
            _ => rng.random_range(1.05..1.55),
        };
        let free = !matches!(
            with,
            With::Stroller
                | With::ManualWheelchair
                | With::PowerWheelchair
                | With::Cane
                | With::WhiteCane
                | With::Cart
        );
        let bold = free && kind != WalkerKind::Child;
        let calls = matches!(with, With::Alone | With::Tote) && kind != WalkerKind::Child;
        let calls = calls && kind != WalkerKind::Jogger && rng.random_bool(0.12);
        // People keep right.
        let usual = -rng.random_range(0.1..0.9);
        Mind {
            pause: None,
            level: [f64::NEG_INFINITY, f64::INFINITY],
            habit: if calls { Doing::Phone } else { Doing::Nothing },
            slips: f64::NEG_INFINITY,
            path: vec![],
            along: vec![],
            s: 0.0,
            tip: Tip::End,
            crosses: vec![],
            pace,
            aside: usual,
            keeps: usual,
            usual,
            roams: rng.random_range(-3.2..2.4),
            shift: 0.0,
            detour: 0.0,
            room: [f64::NEG_INFINITY, f64::INFINITY],
            go: 0.0,
            patience: rng.random_range(1.0..9.0),
            bold: bold && rng.random_bool((0.22 * self.config.mistakes).clamp(0.0, 1.0)),
            back: 0.35 + rng.random_range(0.0f64..1.0).powi(2) * 2.2,
            wait: 0.0,
            sign: None,
            leader: None,
            leaving: false,
            rng: Pcg32::new(rng.random(), 7),
        }
    }

    /// Continues a path along a footway, or along a side of a street.
    fn set_out(
        &mut self,
        m: &mut Mind,
        world: &World,
        edge: EdgeIx,
        side: f64,
        at: f64,
        ahead: bool,
    ) {
        let start = m.end();
        let g = self.streets.graph.clone();
        let e = &g.edges[edge.ix()];
        let road = Road::new(edge, ahead);
        // `side` counts along the points, and the tip's along the way.
        let side = if ahead { side } else { -side };
        let line = beside(&g, road, side);
        let whole: f64 = length(&line);
        let from = if ahead { at } else { whole - at };
        let mut done = 0.0;
        for (i, p) in line.iter().enumerate() {
            if i > 0 {
                let step = p.truncate().distance(line[i - 1].truncate());
                if from >= done && from < done + step {
                    m.push(line[i - 1].lerp(*p, (from - done) / step));
                }
                done += step;
            }
            if done > from {
                m.push(*p);
            }
        }
        if side == 0.0 {
            let node = if ahead { e.to } else { e.from };
            m.tip = Tip::Foot { node, edge };
        } else {
            m.tip = Tip::Side { road, side };
            self.cut_at_corner(m, road, side);
        }
        self.mark_streets(m, world, start);
    }

    fn admit(
        &mut self,
        world: &World,
        mut m: Mind,
        kind: WalkerKind,
        with: With,
        look: u32,
        presence: f64,
    ) -> WalkerId {
        self.plan_walk(&mut m, world);
        if m.leader.is_none() && m.out_of_doors() {
            m.keeps = free_line(world, &m);
            m.aside = m.keeps;
        }
        self.walkers.next += 1;
        let id = WalkerId(self.walkers.next);
        let (p, t) = m.at(m.s);
        let position = grounded(world, p + (t.perp() * (m.aside + m.shift)).extend(0.0));
        self.walkers.list.push(Walker {
            id,
            kind,
            with,
            look,
            position,
            heading: t.to_angle(),
            previous: (position, t.to_angle()),
            speed: m.pace,
            gait: Gait::Walking,
            doing: m.habit,
            presence,
        });
        self.walkers.minds.push(m);
        id
    }

    /// Moves the path from meter `start` on off the pavement beside it, and
    /// finds where it crosses streets.
    fn mark_streets(&mut self, m: &mut Mind, world: &World, start: f64) {
        const STEP: f64 = 1.5;
        /// Meters from the edge of the pavement.
        const CLEAR: f64 = 1.0;
        let whole = m.end();
        if whole - start < 0.1 {
            return;
        }
        let count = ((whole - start) / STEP).ceil().max(1.0);
        let spots: Vec<_> = (1..=count as usize)
            .map(|k| m.at(start + (whole - start) * k as f64 / count))
            .collect();
        let keep = m.along.partition_point(|&d| d <= start + 0.01).max(1);
        m.path.truncate(keep);
        m.along.truncate(keep);
        let g = self.streets.graph.clone();
        // Where the present crossing began, where it was last seen, on which
        // road, and whether all of it is minor.
        let mut open: Option<(f64, f64, EdgeIx, bool)> = None;
        let mut pushed: Option<DVec2> = None;
        for (p, t) in spots {
            let mut p = p;
            let mut street = None;
            if let Some(hit) = world.nearest_lane(p, None, CLEAR, |_, _| true) {
                let e = &g.edges[hit.edge.ix()];
                let lane = &e.lanes[hit.lane];
                let axis = DVec2::from_angle(hit.heading);
                let offset = e.lane_offset(hit.lane) as f64;
                // Meters to the right along the lane's direction.
                let right = if lane.forward { offset } else { -offset } - hit.offset;
                let half = e.width() as f64 / 2.0;
                let deep = half + CLEAR - right.abs();
                let along = axis.dot(t).abs() > 0.8;
                let out = -axis.perp() * right.signum();
                let moved = p + (out * deep.max(0.0)).extend(0.0);
                let off = |q: DVec3| {
                    let near = world.nearest_lane(q, None, CLEAR, |_, _| true);
                    near.is_none_or(|h| h.outside > 0.5)
                };
                // Jumping from one side to the other would cross the street.
                let push = (moved - p).truncate();
                let steady = pushed.is_none_or(|q: DVec2| q.distance(push) < 1.6);
                if along && deep < 3.5 && steady && off(moved) {
                    p = moved;
                    pushed = Some(push);
                } else if hit.outside < 0.4 {
                    street = Some((hit.edge, minor(e.class)));
                }
            } else {
                pushed = None;
            }
            m.push(p);
            let s = m.end();
            open = match (open, street) {
                (Some((from, _, e, small)), Some((_, o))) => Some((from, s, e, small && o)),
                (None, Some((e, o))) => Some((s, s, e, o)),
                (Some(o), None) => {
                    self.add_cross(m, world, o);
                    None
                }
                (None, None) => None,
            };
        }
        if let Some(o) = open {
            self.add_cross(m, world, o);
        }
    }

    fn add_cross(
        &mut self,
        m: &mut Mind,
        world: &World,
        (from, to, edge, minor): (f64, f64, EdgeIx, bool),
    ) {
        if to - from > 32.0 {
            // A walk on the pavement itself: nobody goes there.
            let keep = m.along.partition_point(|&d| d < from - 1.5).max(2);
            if keep < m.path.len() {
                m.path.truncate(keep);
                m.along.truncate(keep);
            }
            m.tip = Tip::End;
            return;
        }
        let middle = m.at((from + to) / 2.0).0.truncate();
        let sign = self.sign_near(edge, middle);
        m.cross(Cross {
            from: (from - 0.9).min(curb(m, world, from, -0.5) - 0.4),
            to: (to + 0.9).max(curb(m, world, to, 0.5) + 0.4),
            sign,
            minor,
            jay: false,
        });
    }

    /// The signalized crosswalk over a road at a point beside an intersection.
    fn sign_near(&mut self, road: EdgeIx, here: DVec2) -> Option<(JunctionIx, u8)> {
        let g = self.streets.graph.clone();
        let mut best: Option<(f64, JunctionIx, u8)> = None;
        for ahead in [true, false] {
            let mut e = road;
            let r = &g.edges[e.ix()];
            let mut at = if ahead { r.to } else { r.from };
            for _ in 0..6 {
                let n = &g.nodes[at.ix()];
                if let Some(j) = n.junction {
                    if g.junctions[j.ix()].control == Control::Signal {
                        let hub = self.streets.hub(j);
                        for (k, a) in hub.arms.iter().enumerate() {
                            let Some((p, q)) = a.crosswalk else { continue };
                            let gap = ((p + q) / 2.0).distance(here);
                            if gap < 13.0 && best.is_none_or(|b| gap < b.0) {
                                best = Some((gap, j, k as u8));
                            }
                        }
                    }
                    break;
                }
                if xy(n.pos).distance(here) > 45.0 {
                    break;
                }
                let next = n
                    .edges
                    .iter()
                    .find(|&&o| o != e && drivable(g.edges[o.ix()].class));
                let Some(&o) = next else { break };
                e = o;
                let r = &g.edges[e.ix()];
                at = if r.from == at { r.to } else { r.from };
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// Someone beside a street turns at the corner, before the crosswalk.
    fn cut_at_corner(&mut self, m: &mut Mind, road: Road, side: f64) {
        let Some((hub, arm)) = self.corner(road) else {
            return;
        };
        let Some((p, q)) = hub.arms[arm].crosswalk else {
            return;
        };
        // The arm points away from the intersection, and the walker comes in.
        let corner = if side > 0.0 { q } else { p };
        let out = hub.arms[arm].dir;
        while m.path.len() > 2 {
            let last = m.path[m.path.len() - 1].truncate();
            let before = m.path[m.path.len() - 2].truncate();
            if (last - corner).dot(out) >= 0.0 {
                break;
            }
            if (before - corner).dot(out) < 0.0 {
                m.path.pop();
                m.along.pop();
                continue;
            }
            let (a, b) = ((before - corner).dot(out), (last - corner).dot(out));
            let f = a / (a - b);
            let z = m.path[m.path.len() - 1];
            let at = m.path[m.path.len() - 2].lerp(z, f);
            m.path.pop();
            m.along.pop();
            m.push(at);
            break;
        }
    }

    /// The intersection at the end of a road, and the road's arm there.
    fn corner(&mut self, road: Road) -> Option<(std::sync::Arc<Hub>, usize)> {
        let g = self.streets.graph.clone();
        let node = road.end(&g);
        let j = g.nodes[node.ix()].junction?;
        let hub = self.streets.hub(j);
        let arm = hub.arms.iter().position(|a| a.edge == road.edge())?;
        Some((hub, arm))
    }

    /// Extends a path far enough to see the next crossing.
    fn plan_walk(&mut self, m: &mut Mind, world: &World) {
        for _ in 0..12 {
            if m.end() > m.s + PLAN {
                return;
            }
            match m.tip {
                Tip::Foot { node, edge } => self.walk_on(m, world, node, edge),
                Tip::Side { road, side } => self.walk_around(m, world, road, side),
                Tip::End => return,
            }
        }
    }

    fn walk_on(&mut self, m: &mut Mind, world: &World, node: NodeIx, came: EdgeIx) {
        let g = self.streets.graph.clone();
        let n = m.path.len();
        let way = if n > 1 {
            (m.path[n - 1] - m.path[n - 2])
                .truncate()
                .normalize_or(DVec2::X)
        } else {
            DVec2::X
        };
        let mut options: Vec<(EdgeIx, bool, f64)> = Vec::new();
        let mut total = 0.0;
        for &o in &g.nodes[node.ix()].edges {
            let e = &g.edges[o.ix()];
            if o == came || !foot(e.class) || e.points.len() < 2 {
                continue;
            }
            let ahead = e.from == node;
            let k = e.points.len();
            let (a, b) = if ahead {
                (e.points[0], e.points[1])
            } else {
                (e.points[k - 1], e.points[k - 2])
            };
            let turn = (xy(b) - xy(a)).normalize_or(DVec2::X).dot(way);
            let taste = if e.class == RoadClass::Cycleway {
                0.4
            } else {
                1.0
            };
            let w = taste * (turn * 1.6).exp();
            total += w;
            options.push((o, ahead, w));
        }
        let mut pick = m.rng.random_range(0.0..1.0) * total;
        for (o, ahead, w) in options {
            pick -= w;
            if pick <= 0.0 {
                let whole = length(&beside(&g, Road::new(o, ahead), 0.0));
                self.set_out(m, world, o, 0.0, if ahead { 0.0 } else { whole }, ahead);
                return;
            }
        }
        m.tip = Tip::End;
    }

    /// Goes around a corner, or along the next piece of the street.
    fn walk_around(&mut self, m: &mut Mind, world: &World, road: Road, side: f64) {
        let g = self.streets.graph.clone();
        m.tip = Tip::End;
        let Some((hub, arm)) = self.corner(road) else {
            let node = road.end(&g);
            let on = rtd_world::surface::ribbon::continuation(&g, road.edge(), node);
            if let Some(next) = on {
                let ahead = g.edges[next.ix()].from == node;
                let along = if ahead { side } else { -side };
                if sidewalk(&g, next, along) {
                    let at = if ahead { 0.0 } else { f64::MAX };
                    self.set_out_whole(m, world, next, along, at, ahead);
                }
            }
            return;
        };
        let count = hub.arms.len();
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|a, b| {
            let angle = |k: &usize| hub.arms[*k].dir.to_angle();
            angle(a).total_cmp(&angle(b))
        });
        let Some(mut here) = order.iter().position(|&k| k == arm) else {
            return;
        };
        // Coming in on the right, the corner is on the arm's left side, and
        // the next arm lies counterclockwise.
        let turn: isize = if side < 0.0 { 1 } else { -1 };
        for leg in 0..3 {
            here = (here as isize + turn).rem_euclid(count as isize) as usize;
            let k = order[here];
            let a = &hub.arms[k];
            // Out along the near side of this arm, or across it.
            let near = -turn as f64;
            let out = self.leaves_on(&g, a.edge, a.dir, near);
            let chance = if leg == 2 { 1.0 } else { 0.4 };
            if let Some((ahead, along)) = out
                && m.rng.random_bool(chance)
            {
                let from = a.crosswalk.map(|(p, q)| if near > 0.0 { p } else { q });
                self.leave_corner(m, world, a.edge, along, ahead, from);
                return;
            }
            let Some((p, q)) = a.crosswalk else { return };
            let (from, to) = if near > 0.0 { (p, q) } else { (q, p) };
            let end = m.path.last().copied().unwrap_or_default();
            if end.truncate().distance(from) > 14.0 {
                return;
            }
            let z = end.z;
            let start = m.end();
            m.push(from.extend(z));
            self.mark_streets(m, world, start);
            let start = m.end();
            m.push(to.extend(z));
            let signal = g.junctions[hub.ix.ix()].control == Control::Signal;
            m.cross(Cross {
                from: curb(m, world, start, -0.5),
                to: m.end(),
                sign: signal.then_some((hub.ix, k as u8)),
                minor: minor(a.class),
                jay: false,
            });
        }
    }

    /// Whether a sidewalk leaves along the left (1) or right (-1) of an arm:
    /// the direction along the edge, and the side along its points.
    fn leaves_on(&self, g: &RoadGraph, edge: EdgeIx, dir: DVec2, side: f64) -> Option<(bool, f64)> {
        let e = &g.edges[edge.ix()];
        let whole = xy(*e.points.last()?) - xy(e.points[0]);
        let ahead = whole.dot(dir) > 0.0;
        let along = if ahead { side } else { -side };
        sidewalk(g, edge, along).then_some((ahead, along))
    }

    fn leave_corner(
        &mut self,
        m: &mut Mind,
        world: &World,
        edge: EdgeIx,
        side: f64,
        ahead: bool,
        from: Option<DVec2>,
    ) {
        let g = self.streets.graph.clone();
        let line = beside(&g, Road::new(edge, true), side);
        let whole = length(&line);
        let mut at = if ahead { 0.0 } else { whole };
        if let Some(q) = from {
            let mut done = 0.0;
            let mut best = f64::INFINITY;
            for w in line.windows(2) {
                let (a, d) = (w[0].truncate(), (w[1] - w[0]).truncate());
                let len = d.length().max(1e-6);
                let f = ((q - a).dot(d) / (len * len)).clamp(0.0, 1.0);
                let gap = (a + d * f).distance(q);
                if gap < best {
                    best = gap;
                    at = done + f * len;
                }
                done += len;
            }
        }
        self.set_out(m, world, edge, side, at, ahead);
    }

    fn set_out_whole(
        &mut self,
        m: &mut Mind,
        world: &World,
        edge: EdgeIx,
        side: f64,
        at: f64,
        ahead: bool,
    ) {
        let whole = length(&beside(
            &self.streets.graph.clone(),
            Road::new(edge, true),
            side,
        ));
        self.set_out(m, world, edge, side, at.min(whole), ahead);
    }
}

/// The ground near a point of a path, which runs straight between its points.
fn grounded(world: &World, p: DVec3) -> DVec3 {
    let hit = world.ground_within(p.truncate(), p.z, 1.2);
    p.with_z(hit.map_or(p.z, |h| h.z))
}

/// How far to the left of the path someone walks next, clear of trees, posts,
/// and benches, and across the whole width of wide pavement.
fn free_line(world: &World, m: &Mind) -> f64 {
    const LOOK: f64 = 4.5;
    /// Meters between a person's middle and the face of a thing.
    const CLEAR: f64 = 0.4;
    let steps = [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, LOOK];
    let steps = steps.map(|ahead| m.at((m.s + ahead).min(m.end())));
    let (p, _) = m.at(m.s + LOOK / 2.0);
    let mut things = Vec::new();
    world.obstacles_near(p.truncate(), LOOK / 2.0 + 4.0, |o| {
        if o.z.0 < p.z + 1.8 && o.z.1 > p.z + 0.3 {
            things.push(*o);
        }
    });
    let spots = |left: f64| steps.map(|(p, t)| (p.truncate() + t.perp() * left).extend(p.z));
    let free = |left: f64| {
        let clear = |q: DVec3| things.iter().all(|o| o.distance(q.truncate()) > CLEAR);
        spots(left).into_iter().all(clear)
    };
    let paved = |left: f64| {
        spots(left).iter().step_by(3).all(|q| {
            let hit = world.ground_within(q.truncate(), q.z, 1.2);
            let plaza = Ground::Land(Some(AreaKind::Plaza));
            hit.is_some_and(|h| {
                matches!(h.ground, Ground::Sidewalk | Ground::Paving) || h.ground == plaza
            })
        })
    };
    let street = |c: &Cross| c.to > m.s && c.from < m.s + 8.0;
    let street = m.crosses.iter().any(street);
    if !street && free(m.roams) && paved(m.roams) {
        return m.roams;
    }
    if free(m.usual) {
        return m.usual;
    }
    let around = [0.4, -0.4, 0.8, -0.8, 1.2, -1.2, 1.6, -1.6].map(|d| m.usual + d);
    let around = around.into_iter().find(|&d| free(d) && paved(d));
    around.unwrap_or(m.usual)
}

/// Room to the right (negative) and to the left of `p` between the walls beside
/// someone who walks along `t`.
fn between_walls(world: &World, p: DVec3, t: DVec2) -> [f64; 2] {
    const LOOK: f64 = 3.0;
    /// Half of a person's width, and meters to look ahead.
    const BODY: f64 = 0.35;
    const AHEAD: f64 = 1.0;
    let mut room = [f64::NEG_INFINITY, f64::INFINITY];
    world.obstacles_near(p.truncate(), LOOK, |o| {
        let solid = matches!(o.kind, ObstacleKind::Building | ObstacleKind::Barrier);
        if !solid || o.z.0 > p.z + 1.8 || o.z.1 < p.z + 0.3 {
            return;
        }
        let [a, b] = [o.a, o.b].map(|q| {
            let r = q - p.truncate();
            DVec2::new(r.dot(t), t.perp_dot(r))
        });
        if a.x.max(b.x) < -BODY || a.x.min(b.x) > AHEAD {
            return;
        }
        let d = b - a;
        let ends = if d.x.abs() < 1e-6 {
            [a.y, b.y]
        } else {
            [-BODY, AHEAD].map(|x| a.y + d.y * ((x - a.x) / d.x).clamp(0.0, 1.0))
        };
        let gap = BODY + o.radius;
        // The path itself leads through any other wall.
        if ends.iter().all(|y| *y > 0.0) {
            room[1] = room[1].min(ends[0].min(ends[1]) - gap);
        } else if ends.iter().all(|y| *y < 0.0) {
            room[0] = room[0].max(ends[0].max(ends[1]) + gap);
        }
    });
    if room[0] > room[1] {
        room = [(room[0] + room[1]) / 2.0; 2];
    }
    room
}

/// The line which people follow on a footway, or beside a road, in the
/// direction of travel.
fn beside(g: &RoadGraph, road: Road, side: f64) -> Vec<DVec3> {
    let e = &g.edges[road.edge().ix()];
    let mut line: Vec<DVec3> = e
        .points
        .iter()
        .map(|p| DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64))
        .collect();
    if !road.forward() {
        line.reverse();
    }
    if side != 0.0 {
        let out = side * (e.width() as f64 / 2.0 + 1.3);
        let n = line.len();
        let old = line.clone();
        for i in 0..n {
            let t = (old[(i + 1).min(n - 1)] - old[i.saturating_sub(1)])
                .truncate()
                .normalize_or(DVec2::X);
            line[i] += (t.perp() * out).extend(0.0);
        }
    }
    line
}

fn length(line: &[DVec3]) -> f64 {
    line.windows(2)
        .map(|w| w[0].truncate().distance(w[1].truncate()))
        .sum()
}

/// Whether an edge has a sidewalk on its left (1) or right (-1).
fn sidewalk(g: &RoadGraph, edge: EdgeIx, side: f64) -> bool {
    let e = &g.edges[edge.ix()];
    if side > 0.0 {
        e.sidewalk_left
    } else {
        e.sidewalk_right
    }
}

/// How a gap in traffic looks from the curb.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Gap {
    Short,
    /// Drivers would have to slow down, and have time to.
    Yielding,
    Clear,
}

struct Train {
    front: DVec2,
    axis: DVec2,
    speed: f64,
    length: f64,
}

impl Traffic {
    pub(crate) fn step_walkers(&mut self, world: &World) {
        if self.config.walkers == 0 {
            return;
        }
        for (w, m) in self.walkers.list.iter_mut().zip(&mut self.walkers.minds) {
            w.previous = (w.position, w.heading);
            m.trim();
        }
        self.walk(world);
        let focus = self.focus;
        for k in (0..self.walkers.list.len()).rev() {
            let w = &self.walkers.list[k];
            let gone = w.presence <= 0.0
                || w.position.distance(focus) > RANGE * 1.15
                || self.walkers.minds[k]
                    .leader
                    .is_some_and(|l| self.walkers.find(l.0).is_none());
            if gone {
                self.walkers.remove(k);
            }
        }
        if self.ticks.is_multiple_of(10) {
            self.survey_walks(world);
            self.populate_walks(world);
        }
        self.look_out();
        self.work.walkers = self.walkers.list.len();
    }

    /// Everyone in the street, or about to step off the curb on a walk sign, as
    /// drivers see them.
    pub(crate) fn lay_out_walkers(&mut self) {
        /// Meters from the curb.
        const NEAR: f64 = 6.0;
        let steps_out = |w: &Walker, m: &Mind| {
            let next = m.crosses.iter().find(|c| c.to > m.s);
            w.speed > 0.5
                && next.is_some_and(|c| {
                    let sign = c.sign.and_then(|s| self.walk_sign(s));
                    c.from - m.s < NEAR && sign == Some(WalkSign::Walk)
                })
        };
        let seen: Vec<Body> = (self
            .walkers
            .list
            .iter()
            .zip(&self.walkers.minds)
            .enumerate())
        .filter(|(_, (w, m))| {
            let crosses = matches!(w.gait, Gait::Crossing { .. });
            (crosses || m.between_crossings() || steps_out(w, m)) && w.presence > 0.5
        })
        .map(|(k, (w, _))| Body {
            rect: Rect {
                center: w.position.truncate(),
                axis: DVec2::from_angle(w.heading),
                half: DVec2::splat(0.35),
            },
            z: w.position.z,
            velocity: w.velocity(),
            owner: Owner::Walker(k as u32),
        })
        .collect();
        for body in seen {
            self.space.add(body);
        }
        let to_curb = self.walkers.minds.iter().map(|m| {
            let leader = m.leader.and_then(|(id, back, _)| {
                let l = self.walkers.find(id)?;
                Some((&self.walkers.minds[l], back))
            });
            let (m, back) = leader.unwrap_or((m, 0.0));
            let next = m.crosses.iter().find(|c| c.to > m.s);
            next.map_or(0.0, |c| c.to - m.s + back)
        });
        self.walkers.to_curb = to_curb.collect();
    }

    fn walk(&mut self, world: &World) {
        let trains: Vec<Train> = self.trains_near();
        let mut list = std::mem::take(&mut self.walkers.list);
        let mut minds = std::mem::take(&mut self.walkers.minds);
        for k in 0..list.len() {
            if minds[k].leader.is_some() {
                continue;
            }
            let turn = self.ticks + list[k].id.0 as u64;
            if turn.is_multiple_of(10) {
                self.plan_walk(&mut minds[k], world);
            }
            if turn.is_multiple_of(100) {
                // Whoever is on the way to a door goes there.
                if minds[k].pause.is_none() && minds[k].level[1].is_infinite() {
                    self.jaywalk(&mut minds[k], world);
                    self.linger(&mut minds[k]);
                    self.visit(&mut minds[k], list[k].with, world);
                }
            }
            if turn.is_multiple_of(5) {
                keep_apart(k, &list, &mut minds);
            }
            self.stride(&mut list[k], &mut minds[k], &trains, world);
        }
        for k in 0..list.len() {
            let Some((id, back, beside)) = minds[k].leader else {
                continue;
            };
            let Some(l) = list.iter().position(|w| w.id == id) else {
                continue;
            };
            let (o, lead) = (&minds[l], list[l].clone());
            let (p, t) = o.at(o.s - back);
            let left = (o.aside + o.shift).clamp(o.room[0], o.room[1]);
            let mut to = p + (t.perp() * (left + beside)).extend(0.0);
            let spot = Rect {
                center: to.truncate(),
                axis: t,
                half: DVec2::splat(0.4),
            };
            let door = o.s < o.level[0] - 0.5 || o.s > o.level[1] - 1.5;
            let mut tight = left + beside > o.room[1];
            let next = to.truncate() + t * 0.6;
            world.obstacles_near(next, 1.0, |o| {
                let post = o.kind != ObstacleKind::Building && o.kind != ObstacleKind::Barrier;
                let level = o.z.0 < p.z + 1.8 && o.z.1 > p.z + 0.3;
                tight |= post && level && o.distance(next) < 0.7;
            });
            if door || tight || self.space.vehicle_at(&spot, p.z).is_some() {
                // Falls in line.
                let (p, t) = o.at(o.s - back.max(0.0) - 0.9);
                to = p + (t.perp() * left).extend(0.0);
            }
            let w = &mut list[k];
            let step = (to - w.position).truncate();
            let step = step.clamp_length_max((lead.speed * 1.6).max(1.6) * DT);
            let to = (w.position.truncate() + step).extend(to.z);
            w.gait = lead.gait;
            w.speed = lead.speed;
            w.presence = lead.presence;
            let talks = matches!(lead.doing, Doing::Talk | Doing::Smoke);
            w.doing = if talks { Doing::Talk } else { minds[k].habit };
            let gap = lead.position.truncate() - to.truncate();
            let look = if talks && lead.speed == 0.0 { gap } else { t };
            let flat = o.out_of_doors().then_some(world);
            self.pose(w, to, look.to_angle(), flat);
        }
        self.walkers.list = list;
        self.walkers.minds = minds;
    }

    /// Puts someone on the ground of `world`, or exactly at `to` without one.
    fn pose(&self, w: &mut Walker, to: DVec3, heading: f64, world: Option<&World>) {
        let turn = (heading - w.heading + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        w.heading += turn.clamp(-4.0 * DT, 4.0 * DT);
        w.position = world.map_or(to, |world| grounded(world, to));
    }

    fn stride(&mut self, w: &mut Walker, m: &mut Mind, trains: &[Train], world: &World) {
        let snow = self.weather.snow_cover.max(self.weather.ice);
        let mut speed = m.pace * (1.0 - 0.25 * snow);
        let here = w.position.truncate();
        let next = m.crosses.iter().find(|c| c.to > m.s).copied();
        let crossing = next.filter(|c| c.from <= m.s);
        let mut waits = false;
        let mut yields = false;
        if let Some(c) = crossing {
            speed *= 1.1;
            let sign = c.sign.and_then(|s| self.walk_sign(s));
            if !matches!(sign, None | Some(WalkSign::Walk)) {
                speed = speed.max(m.pace.min(2.0) * 1.35);
            }
            if self.held_up(w, m) || self.lets_pass(w, m) {
                speed = 0.0;
            }
            // The side of a turning vehicle cuts in.
            let t = m.at(m.s).1;
            let out = self.space.mover_beside(here, w.position.z, 1.2);
            let out = out.map_or(DVec2::ZERO, DVec2::normalize_or_zero);
            let side = out.dot(t);
            if out != DVec2::ZERO && side.abs() <= 0.3 {
                m.detour = m.shift + 0.8 * out.dot(t.perp()).signum();
            }
            if side.abs() > 0.3 {
                let spot = Rect {
                    center: here + t * side.signum() * 0.1,
                    axis: t,
                    half: DVec2::splat(0.35),
                };
                speed = 0.0;
                if self.space.vehicle_at(&spot, w.position.z).is_none() {
                    m.s = (m.s + 2.0 * DT * side.signum()).max(c.from - 1.0);
                }
            }
        } else if let Some(c) = next
            && c.from >= m.go
        {
            let left = c.from - if c.minor { 0.2 } else { m.back } - m.s;
            if left < 1.5 && (self.ticks + w.id.0 as u64).is_multiple_of(3) {
                let sign = c.sign.and_then(|s| self.walk_sign(s));
                if self.steps_off(w, m, &c, sign) {
                    m.go = c.to;
                    m.sign = sign;
                    m.wait = 0.0;
                }
            }
            if c.from >= m.go {
                speed = speed.min(left.max(0.0) / DT);
                waits = left < 0.1;
            }
            // Cars which cut the corner make people step back.
            let toes = Rect {
                center: here,
                axis: m.at(m.s).1,
                half: DVec2::splat(1.5),
            };
            let car = self.space.vehicle_at(&toes, w.position.z);
            let cuts = left < 3.0 && car.is_some_and(|v| v.length() > 0.5);
            let mut way = (m.wait > 3.0 && left < 7.0 && self.time > m.slips)
                .then(|| self.barred(w))
                .flatten();
            if way.is_some() && m.wait > 12.0 {
                // Stepping aside did not help, so wait at the curb again.
                way = None;
                m.slips = self.time + 6.0;
                m.back = 0.5;
            }
            if let Some(d) = way.as_ref().and_then(|w| self.aside_of(m, w)) {
                m.detour = m.shift + d;
            }
            yields = way.is_some();
            if cuts || yields {
                speed = 0.0;
                // Not back into the street which was just crossed.
                let island = m.crosses.iter().filter(|o| o.to <= c.from);
                let island = island.map(|o| o.to).fold(0.0, f64::max);
                m.s = (m.s - 2.0 * DT).max(island.min(m.s));
                let most = if yields { 8.0 } else { 5.0 };
                m.back = m.back.max((c.from - m.s).min(most));
            }
        }
        if crossing.is_none() && !yields && self.held_up(w, m) {
            speed = 0.0;
        }
        let mut stands = None;
        if let Some(p) = &mut m.pause {
            speed = speed.min((p.at - m.s).max(0.0) / DT);
            if p.at - m.s < 0.01 {
                p.seconds -= DT;
                stands = Some(p.doing);
                if p.seconds <= 0.0 {
                    m.pause = None;
                }
            }
        }
        let t = m.at(m.s).1;
        if crossing.is_none() && speed > 0.0 {
            let step = Rect {
                center: here + t * 0.8,
                axis: t,
                half: DVec2::splat(0.5),
            };
            let car = self.space.vehicle_at(&step, w.position.z);
            if car.is_some_and(|v| v.length() > 0.5) {
                speed = 0.0;
            }
        }
        for train in trains {
            let to = |p: DVec2| {
                let r = p - train.front;
                (r.dot(train.axis), train.axis.perp_dot(r).abs())
            };
            let ((along, now), (_, soon)) = (to(here), to(here + t * 2.5));
            let near = along > -train.length - 3.0 && along < train.speed * 7.0 + 5.0;
            if near && now > 2.2 && soon < 2.4 {
                speed = 0.0;
                waits = true;
            }
        }
        // Whoever was held up at the curb looks again before stepping out.
        if speed == 0.0
            && let Some(c) = next
            && c.from > m.s
        {
            m.go = m.go.min(c.from);
        }
        if !m.out_of_doors() {
            m.detour = -m.aside;
        }
        if m.shift != m.detour {
            let to = m.shift + (m.detour - m.shift).clamp(-0.8 * DT, 0.8 * DT);
            let (p, t) = m.at(m.s);
            let near = |shift: f64| {
                let spot = Rect {
                    center: p.truncate() + t.perp() * (m.aside + shift),
                    axis: t,
                    half: DVec2::splat(0.3),
                };
                self.space.vehicle_at(&spot, p.z)
            };
            // Whoever stands close beside a stopped vehicle can still walk along
            // its side.
            let stopped = |v: DVec2| v.length() < 0.3;
            if near(to).is_none_or(|v| stopped(v) && near(m.shift).is_some_and(stopped)) {
                m.shift = to;
            }
        }
        m.s = (m.s + speed * DT).min(m.end());
        m.wait = if speed < 0.05 { m.wait + DT } else { 0.0 };
        if matches!(m.tip, Tip::End) && m.s >= m.end() - 0.3 {
            m.leaving = true;
        }
        if (10.0 - DT..10.0).contains(&m.wait)
            && (world.nearest_lane(w.position, None, 0.5, |_, _| true))
                .is_some_and(|l| l.outside <= 0.0)
        {
            tracing::debug!(
                id = w.id.0,
                at = ?w.position,
                along = m.s,
                go = m.go,
                shift = m.shift,
                tip = ?m.tip,
                path = ?m.path,
                crosses = ?m.crosses,
                "stands in the street"
            );
        }
        w.speed = speed;
        w.doing = stands.unwrap_or(m.habit);
        w.gait = if m.crosses.iter().any(|c| c.from <= m.s && c.to > m.s) {
            Gait::Crossing { sign: m.sign }
        } else if waits {
            Gait::Waiting
        } else {
            Gait::Walking
        };
        w.presence = if m.leaving {
            w.presence - DT / 1.2
        } else {
            (w.presence + DT / 1.2).min(1.0)
        };
        if (self.ticks + u64::from(w.id.0)).is_multiple_of(5) {
            m.keeps = if m.out_of_doors() {
                free_line(world, m)
            } else {
                m.usual
            };
        }
        m.aside += (m.keeps - m.aside).clamp(-0.6 * DT, 0.6 * DT);
        let (p, t) = m.at(m.s);
        m.room = if m.out_of_doors() {
            between_walls(world, p, t)
        } else {
            [f64::NEG_INFINITY, f64::INFINITY]
        };
        let left = (m.aside + m.shift).clamp(m.room[0], m.room[1]);
        let to = p + (t.perp() * left).extend(0.0);
        // Around a corner, whoever keeps to a side would jump.
        let step = (to - w.position).truncate();
        let step = step.clamp_length_max((m.pace * 1.6).max(1.6) * DT);
        let to = (w.position.truncate() + step).extend(to.z);
        // Whoever comes along walks on the left, and so does the street from the
        // wall of a shop.
        let talks = stands == Some(Doing::Talk);
        let turns = talks || stands.is_some() && m.s < m.level[0];
        let look = if turns { t.perp() } else { t };
        self.pose(w, to, look.to_angle(), m.out_of_doors().then_some(world));
    }

    /// The way of a vehicle which waits for someone at the curb to get out of
    /// the way.
    fn barred(&self, w: &Walker) -> Option<Swath<'_>> {
        let near = |p: DVec3, speed: f64| {
            speed < 0.5
                && (w.position - p).truncate().length() < 6.0
                && (w.position.z - p.z).abs() < 3.0
        };
        let here = w.position.truncate();
        let mut others = self.vehicles.iter().zip(&self.drivers);
        let other = others.find_map(|(v, d)| {
            let way = Swath {
                course: &d.course,
                x: d.x,
                aside: d.aside,
                half: v.sections[0].width / 2.0,
            };
            let waits = matches!(d.cause, Cause::Behind(Owner::Walker(_)));
            (waits && near(v.front(), v.speed) && way.covers(here, 5.0)).then_some(way)
        });
        other.or_else(|| {
            let p = self.player.as_ref().filter(|p| !p.doors_open)?;
            let course = self.player_course.as_ref()?;
            let (c, along) = course.at(self.player_x);
            let way = Swath {
                course,
                x: self.player_x,
                aside: along.perp_dot((p.position - c).truncate()),
                half: p.sections.first()?.half.y,
            };
            (near(p.position, p.speed) && way.covers(here, 5.0)).then_some(way)
        })
    }

    /// How far to step aside to be out of a vehicle's way.
    fn aside_of(&self, m: &Mind, way: &Swath) -> Option<f64> {
        let (p, t) = m.at(m.s);
        let spots = (0..=8).flat_map(|k| [f64::from(k) * 0.8, f64::from(k) * -0.8]);
        // Whoever has chosen a spot keeps to that choice.
        std::iter::once(m.detour - m.shift).chain(spots).find(|d| {
            let q = p.truncate() + t.perp() * (m.aside + m.shift + d);
            let spot = Rect {
                center: q,
                axis: t,
                half: DVec2::splat(0.3),
            };
            self.space.vehicle_at(&spot, p.z).is_none() && !way.covers(q, 16.0)
        })
    }

    /// Whether a vehicle stands right ahead.  Looks for a way around.
    fn held_up(&self, w: &Walker, m: &mut Mind) -> bool {
        // Whoever cars box in slips through between them in the end.
        if m.wait > 9.0 && m.crosses.iter().any(|c| c.from <= m.s && c.to > m.s) {
            m.slips = self.time + 5.0;
        }
        let (p, t) = m.at(m.s);
        let ahead = |shift: f64, far: f64| Rect {
            center: p.truncate() + t * (0.35 + far / 2.0) + t.perp() * (m.aside + shift),
            axis: t,
            half: DVec2::new(far / 2.0, 0.35),
        };
        if self.time < m.slips {
            // Never into a vehicle which moves.
            let moving = self.space.vehicle_at(&ahead(m.shift, 1.5), p.z);
            return moving.is_some_and(|v| v.length() > 0.2);
        }
        let look = (self.ticks + w.id.0 as u64).is_multiple_of(3);
        if look && m.detour != 0.0 && self.space.vehicle_at(&ahead(0.0, 4.0), p.z).is_none() {
            m.detour = 0.0;
        }
        let moving = self.space.vehicle_at(&ahead(m.shift, 2.4), p.z);
        if moving.is_some_and(|v| v.length() > 1.0) {
            return true;
        }
        if let Some(v) = self.space.vehicle_at(&ahead(m.shift, 0.8), p.z) {
            if v.length() < 0.3 && m.wait > 0.8 && look {
                let spots = (1..=9).flat_map(|k| [k as f64 * 0.8, k as f64 * -0.8]);
                let free = |d: &f64| {
                    self.space
                        .vehicle_at(&ahead(m.shift + d, 3.2), p.z)
                        .is_none()
                };
                if let Some(d) = spots.into_iter().find(free) {
                    m.detour = m.shift + d;
                }
            }
            return true;
        }
        false
    }

    /// Whether to let a car go which cannot stop anymore.
    fn lets_pass(&self, w: &Walker, m: &Mind) -> bool {
        let here = w.position.truncate();
        let t = m.at(m.s).1;
        let next = here + t * 1.4;
        let mover = |front: DVec2, axis: DVec2, speed: f64, half: f64| {
            if speed < 1.5 {
                return false;
            }
            let reach = |q: DVec2| {
                let r = q - front;
                (r.dot(axis), axis.perp_dot(r).abs())
            };
            let ((along, now), (_, soon)) = (reach(here), reach(next));
            let need = speed * speed / 2.0 / (along - 1.0).max(0.1);
            along > 0.0
                && along < speed * 2.5
                && now > half + 0.5
                && soon < half + 0.5
                && need > 3.0
        };
        let player = self.player.as_ref().filter(|p| !p.sections.is_empty());
        self.vehicles.iter().any(|v| {
            let near = v.front().distance_squared(w.position) < 900.0;
            near && mover(
                v.front().truncate(),
                v.heading(),
                v.speed,
                v.sections[0].width / 2.0,
            )
        }) || player.is_some_and(|p| {
            let s = &p.sections[0];
            mover(p.position.truncate(), s.axis, p.speed, s.half.y)
        })
    }

    /// Whether anyone waits for the pedestrian signal across an arm.
    pub(crate) fn waits_at(&self, junction: JunctionIx, hub: &Hub) -> Vec<bool> {
        let mut out = vec![false; hub.arms.len()];
        for (w, m) in self.walkers.list.iter().zip(&self.walkers.minds) {
            let next = m.crosses.iter().find(|c| c.to > m.s);
            if w.gait == Gait::Waiting
                && let Some((j, arm)) = next.and_then(|c| c.sign)
                && j == junction
            {
                out[arm as usize] = true;
            }
        }
        out
    }

    pub(crate) fn walk_sign(&self, (j, arm): (JunctionIx, u8)) -> Option<WalkSign> {
        let s = self.signals.get(&j)?;
        Some(s.controller.walk(&s.plan, arm as usize))
    }

    /// Whether someone at the curb starts across.
    fn steps_off(&self, w: &Walker, m: &Mind, c: &Cross, sign: Option<WalkSign>) -> bool {
        let span = c.to - c.from + m.back;
        let toes = Rect {
            center: w.position.truncate(),
            axis: DVec2::X,
            half: DVec2::splat(1.0),
        };
        let car = self.space.vehicle_at(&toes, w.position.z);
        if car.is_some_and(|v| v.length() > 0.5) {
            return false;
        }
        match sign {
            Some(WalkSign::Walk) => self.gap(w, m, c, 0.3) > Gap::Short,
            Some(WalkSign::Clearing { seconds }) => {
                span / (m.pace * 1.25) < seconds as f64 && self.gap(w, m, c, 0.5) > Gap::Short
            }
            Some(WalkSign::DontWalk) => {
                m.bold && m.wait > 2.0 && span < 16.0 && self.gap(w, m, c, 2.5) == Gap::Clear
            }
            None => match self.gap(w, m, c, 1.5) {
                Gap::Clear => true,
                Gap::Yielding => !c.jay && m.wait > m.patience,
                Gap::Short => false,
            },
        }
    }

    /// Looks for traffic about to pass over a crossing.  `margin` is in
    /// seconds.
    fn gap(&self, w: &Walker, m: &Mind, c: &Cross, margin: f64) -> Gap {
        /// Meters within which the way of a vehicle is followed around turns.
        const NEAR: f64 = 40.0;
        let (a, b) = (m.at(c.from).0, m.at(c.to).0);
        let (start, way) = (a.truncate(), (b - a).truncate());
        let long = way.length().max(0.1);
        let lead = (c.from - m.s).max(0.0);
        let z = w.position.z;
        let edge = |half: f64| (half + 0.8) / long;
        // How far ahead a straight way meets the line across the street, and
        // where on that line.
        let straight = |from: DVec2, axis: DVec2| {
            let cross = axis.perp_dot(way);
            let r = start - from;
            (cross.abs() >= 0.2 * long).then(|| (r.perp_dot(way) / cross, r.perp_dot(axis) / cross))
        };
        let on_course = |course: &Course, x: f64, aside: f64, length: f64, half: f64| {
            const STEP: f64 = 2.0;
            let reach = -edge(half)..1.0 + edge(half);
            let at = |k: i32| {
                let (p, t) = course.at(x + STEP * f64::from(k));
                p.truncate() + t.perp() * aside
            };
            let behind = ((length + 1.0) / STEP).ceil() as i32;
            (-behind..(NEAR / STEP) as i32).find_map(|k| {
                let (p, q) = (at(k), at(k + 1));
                let gap = q - p;
                let (t, u) = straight(p, gap.normalize_or_zero())?;
                ((0.0..gap.length()).contains(&t) && reach.contains(&u))
                    .then_some((STEP * f64::from(k) + t, u))
            })
        };
        let judge = |front: DVec3,
                     axis: DVec2,
                     speed: f64,
                     length: f64,
                     half: f64,
                     course: Option<(&Course, f64, f64)>| {
            let r = start - front.truncate();
            if speed < 0.5 || r.length_squared() > 110.0 * 110.0 || (front.z - z).abs() > 4.0 {
                return Gap::Clear;
            }
            let edge = edge(half);
            // Turning traffic heads elsewhere than now.
            let meets = match course.filter(|_| r.length_squared() < NEAR * NEAR) {
                Some((course, x, aside)) => on_course(course, x, aside, length, half),
                None => straight(front.truncate(), axis),
            };
            let Some((t, u)) = meets else {
                return Gap::Clear;
            };
            if t < -length - 1.0 || !(-edge..1.0 + edge).contains(&u) {
                return Gap::Clear;
            }
            let (arrives, leaves) = ((t - 1.0) / speed, (t + length + 1.0) / speed);
            let pass = |u: f64| (lead + u.clamp(0.0, 1.0) * long) / m.pace;
            if arrives > pass(u + edge) + margin || leaves < pass(u - edge) - 0.3 {
                return Gap::Clear;
            }
            if t > 4.0 && speed * speed / (2.0 * (t - 3.5)) < 1.9 {
                Gap::Yielding
            } else {
                Gap::Short
            }
        };
        let mut worst = Gap::Clear;
        for (v, d) in self.vehicles.iter().zip(&self.drivers) {
            let half = v.sections[0].width / 2.0;
            // Trains have no course.
            let course = (!d.course.segs.is_empty()).then_some((&d.course, d.x, d.aside));
            let gap = judge(v.front(), v.heading(), v.speed, v.length(), half, course);
            worst = worst.min(gap);
            if worst == Gap::Short {
                return worst;
            }
        }
        if let Some(p) = &self.player
            && let Some(s) = p.sections.first()
        {
            let course = self.player_course.as_ref().map(|c| (c, self.player_x, 0.0));
            let gap = judge(p.position, s.axis, p.speed, p.length(), s.half.y, course);
            worst = worst.min(gap);
        }
        worst
    }

    /// Heads across the street between intersections now and then.
    fn jaywalk(&mut self, m: &mut Mind, world: &World) {
        let far = |c: &Cross| c.from > m.s + 18.0 || c.to < m.s - 8.0;
        if !m.bold || !m.crosses.iter().all(far) || !m.rng.random_bool(0.12) {
            return;
        }
        let from = m.s + 3.0;
        if from > m.end() {
            return;
        }
        let (p, t) = m.at(from);
        let left = if m.rng.random_bool(0.5) { 1.0 } else { -1.0 };
        let out = t.perp() * left;
        for w in [13.0, 17.0, 21.0] {
            let q = p + (out * w + t * 2.0).extend(0.0);
            let Some(hit) = world.nearest_walk(q, 2.5) else {
                continue;
            };
            let middle = p.lerp(q, 0.5);
            let Some(lane) = world.nearest_lane(middle, None, 4.0, |_, _| true) else {
                continue;
            };
            let g = self.streets.graph.clone();
            let street = &g.edges[lane.edge.ix()];
            let calm = street.class >= RoadClass::Secondary
                && street.class <= RoadClass::Residential
                && street.speed_limit < 16.0;
            let curb = (w - street.width() as f64) / 2.0;
            if !calm || curb < 0.4 || curb > 7.0 {
                continue;
            }
            let keep = m.along.partition_point(|&d| d < from);
            m.path.truncate(keep);
            m.along.truncate(keep);
            m.crosses.retain(|c| c.to < from);
            m.push(p);
            let start = m.end();
            m.push(q);
            m.cross(Cross {
                from: start + curb,
                to: start + w - curb,
                sign: None,
                minor: false,
                jay: true,
            });
            let ahead = m.rng.random_bool(0.5);
            self.set_out(m, world, hit.edge, 0.0, hit.dist, ahead);
            return;
        }
    }

    /// Stops for a while now and then, clear of streets and of bus stops.
    fn linger(&self, m: &mut Mind) {
        /// Meters to the nearest crossing.
        const CLEAR: f64 = 10.0;
        /// Meters to the nearest bus stop.
        const BOARDING: f64 = 14.0;
        let at = m.s + 2.0;
        let runs = m.pace > 2.0;
        if runs || !m.out_of_doors() || at > m.end() || !m.rng.random_bool(0.025) {
            return;
        }
        let near = |c: &Cross| c.from < at + CLEAR && c.to > at - CLEAR;
        let spot = m.at(at).0.truncate();
        let mut stops = self.day.schedule.net.stops.iter();
        if m.crosses.iter().any(near) || stops.any(|s| xy(s.pos).distance(spot) < BOARDING) {
            return;
        }
        let (doing, seconds) = if m.habit == Doing::Talk {
            (Doing::Talk, m.rng.random_range(20.0..90.0))
        } else {
            (Doing::Phone, m.rng.random_range(12.0..60.0))
        };
        m.pause = Some(Pause { at, seconds, doing });
    }

    /// Turns off into a shop nearby now and then.
    fn visit(&self, m: &mut Mind, with: With, world: &World) {
        let rolls = matches!(
            with,
            With::Stroller | With::ManualWheelchair | With::PowerWheelchair | With::Cart
        );
        let stays = m.pace > 2.0 || with == With::Dog || m.pause.is_some();
        if stays || !m.out_of_doors() || !m.rng.random_bool(0.1) {
            return;
        }
        let here = m.at(m.s).0;
        let near = |p: DVec3| p.distance(here) < 20.0;
        let shops = self.walkers.doors.iter().filter(|d| {
            let steep = rolls && d.sill.z - d.foot.z > 0.05;
            near(d.foot) && !steep && d.open(self.time)
        });
        let shops = shops.map(|d| (vec![d.foot, d.inside()], f64::INFINITY));
        let squares = self.walkers.shortcuts.iter().filter(|c| {
            let end = c.way.last();
            c.joins.is_some() && end.is_some_and(|p| near(*p))
        });
        let squares = squares.map(|c| (c.way.iter().rev().copied().collect::<Vec<_>>(), c.spread));
        for (way, spread) in shops.chain(squares) {
            let foot = way[0];
            let gap = |s: f64| m.at(s).0.truncate().distance(foot.truncate());
            let spots = (3..=18).map(|k| m.s + f64::from(k));
            let Some(turn) = spots.min_by(|a, b| gap(*a).total_cmp(&gap(*b))) else {
                continue;
            };
            let crosses = |c: &Cross| c.from < turn + 1.0 && c.to > m.s;
            if turn >= m.end() || gap(turn) > 7.0 || m.crosses.iter().any(crosses) {
                continue;
            }
            let p = grounded(world, m.at(turn).0);
            let middle = p.lerp(foot, 0.5);
            if (world.nearest_lane(middle, None, 1.0, |_, _| true)).is_some() {
                continue;
            }
            let keep = m.along.partition_point(|&d| d < turn);
            m.path.truncate(keep);
            m.along.truncate(keep);
            m.crosses.retain(|c| c.to < turn);
            m.push(p);
            way.into_iter().for_each(|p| m.push(p));
            m.level[1] = m.along[m.along.len() - 2];
            m.roams = m.roams.clamp(-spread, spread);
            m.tip = Tip::End;
            return;
        }
    }

    fn trains_near(&self) -> Vec<Train> {
        let mut out: Vec<Train> = self
            .vehicles
            .iter()
            .filter(|v| v.kind == Kind::Train && v.front().distance(self.focus) < 450.0)
            .map(|v| Train {
                front: v.front().truncate(),
                axis: v.heading(),
                speed: v.speed,
                length: v.length(),
            })
            .collect();
        if let Some(p) = &self.player
            && p.kind == PlayerKind::Train
            && let Some(s) = p.sections.first()
        {
            out.push(Train {
                front: p.position.truncate(),
                axis: s.axis,
                speed: p.speed,
                length: p.length(),
            });
        }
        out
    }

    /// Lists who is in the player's way.
    fn look_out(&mut self) {
        self.walkers.ahead.clear();
        let Some(p) = &self.player else { return };
        let Some(s) = p.sections.first().filter(|_| p.kind == PlayerKind::Bus) else {
            return;
        };
        let (front, axis) = (p.position.truncate(), s.axis);
        for w in &self.walkers.list {
            if w.gait == Gait::Walking || w.presence < 0.5 {
                continue;
            }
            let q = w.position.truncate();
            if q.distance_squared(front) > 70.0 * 70.0 {
                continue;
            }
            let straight = (q - front).dot(axis);
            let (distance, left, way) = match &self.player_course {
                Some(c) => {
                    let near = |x: f64| c.at(self.player_x + x).0.truncate().distance_squared(q);
                    let k = (-1..=30)
                        .map(|k| k as f64 * 2.0)
                        .min_by(|a, b| near(*a).total_cmp(&near(*b)))
                        .unwrap_or(0.0);
                    let (at, t) = c.at(self.player_x + k);
                    let r = q - at.truncate();
                    (k + r.dot(t), t.perp_dot(r), t)
                }
                None => (straight, axis.perp_dot(q - front), axis),
            };
            if distance > -0.5 && distance < 60.0 && left.abs() < 14.0 {
                self.walkers.ahead.push(PersonAhead {
                    id: w.id,
                    distance,
                    left,
                    drift: way.perp_dot(w.velocity()),
                    gait: w.gait,
                });
            }
        }
        self.walkers
            .ahead
            .sort_by(|a, b| a.distance.total_cmp(&b.distance));
    }

    // ------------------------------------------------- Population ----

    /// People per kilometer of walk near a place, and the share of students.
    /// Off the main streets, only a `share` of the usual people walk.
    fn people_near(&self, p: DVec2, share: f64) -> (f64, f64) {
        let riders: f64 = self
            .walkers
            .activity
            .iter()
            .map(|(q, n)| n * (1.0 - q.distance(p) / 450.0).max(0.0))
            .sum();
        let hour = (self.time / 3600.0).rem_euclid(24.0);
        let table = if self.weekday() { &WEEKDAY } else { &WEEKEND };
        let (i, f) = (hour as usize % 24, hour.fract());
        let level = table[i] + (table[(i + 1) % 24] - table[i]) * f;
        let mut people = (0.8 + 52.0 * (riders / 10_000.0).powf(0.45)) * level * share;
        let mut students = 0.0;
        let date = self.day.date;
        let day = (date.month(), date.day());
        let minute = hour * 60.0;
        for c in &self.walkers.campuses {
            let gap = DVec2::from_array(c.center).distance(p) / c.radius;
            let on = c.terms.iter().any(|t| within(t, day));
            if gap > 1.3 || !on {
                continue;
            }
            let week = date.weekday().to_monday_zero_offset();
            let ends = if matches!(week, 1 | 3) {
                &c.tth
            } else {
                &c.mwf
            };
            let rush = ends.iter().any(|e| (e - 1.0..e + 14.0).contains(&minute));
            let level = match week {
                5 | 6 => 0.12,
                _ if self.day.holiday => 0.1,
                _ if rush => 1.0,
                _ if (450.0..1140.0).contains(&minute) => 0.3,
                _ => 0.12,
            };
            let here = c.people * level * (1.6 - gap).clamp(0.0, 1.0);
            people += here;
            students += here;
        }
        for s in &self.walkers.seasons {
            let gap = DVec2::from_array(s.center).distance(p) / s.radius;
            if within(&s.dates, day) && (s.hours[0]..s.hours[1]).contains(&hour) {
                people += s.people * (1.6 - gap).clamp(0.0, 1.0);
            }
        }
        people *= self.mood();
        for c in &self.walkers.crowds {
            // Fans come for 90 minutes, and leave within 45.
            let before = (self.time - (c.start - 5400.0)) / 5400.0;
            let after = (self.time - (c.end - 600.0)) / 3300.0;
            let level: f64 = if (0.0..1.0).contains(&before) {
                before
            } else if (0.0..1.0).contains(&after) {
                1.6 * (1.0 - after)
            } else {
                0.0
            };
            let near = (1.0 - c.center.distance(p) / 1200.0).max(0.0);
            people += (c.people / 360.0 * level * near).min(140.0);
        }
        (people.min(150.0), students / people.max(0.01))
    }

    /// The share of people who go out in this weather.
    fn mood(&self) -> f64 {
        // Ordinary rain and snow count as 0.35.
        let falls = |much: f64| (much / 0.35).min(1.0);
        let sky = (1.0 - 0.45 * falls(self.weather.rain))
            * (1.0 - 0.6 * falls(self.weather.snow))
            * (1.0 - 0.2 * self.weather.snow_cover);
        let cold = ((-2.0 - self.weather.temperature) / 25.0).clamp(0.0, 0.5);
        sky * (1.0 - cold)
    }

    /// How many people a way draws, compared with a main street in the same
    /// place.
    fn share(&mut self, world: &World, ix: EdgeIx) -> f64 {
        if let Some(&share) = self.walkers.shares.get(&ix) {
            return share;
        }
        let e = &self.streets.graph.edges[ix.ix()];
        let middle = e.points[e.points.len() / 2].map(f64::from);
        let class = if e.class == RoadClass::Footway {
            let hit = world.nearest_lane(DVec3::from(middle), None, 12.0, |_, _| true);
            hit.map_or(e.class, |h| self.streets.graph.edges[h.edge.ix()].class)
        } else {
            e.class
        };
        let [x, y, z] = middle;
        let ground = world.ground_within(DVec2::new(x, y), z, 1.2);
        let plaza = ground.is_some_and(|h| {
            h.ground == Ground::Paving || h.ground == Ground::Land(Some(AreaKind::Plaza))
        });
        let class = match class {
            _ if plaza => 1.0,
            RoadClass::Residential => 0.3,
            RoadClass::Tertiary | RoadClass::Footway | RoadClass::Cycleway => 0.6,
            c if minor(c) => 0.25,
            _ => 1.0,
        };
        // Some blocks are livelier than others.
        let block = cell(DVec2::new(middle[0], middle[1]));
        let taste = self.rng(("block", block)).random_range(0.65..1.35);
        self.walkers.shares.insert(ix, class * taste);
        class * taste
    }

    fn survey_walks(&mut self, world: &World) {
        let center = self.focus.truncate();
        if let Some((p, t)) = self.walkers.surveyed
            && p.distance(center) < 25.0
            && (self.time - t).abs() < 60.0
        {
            return;
        }
        self.walkers.surveyed = Some((center, self.time));
        let g = self.streets.graph.clone();
        let (a, b) = (cell(center - RANGE), cell(center + RANGE));
        let mut near: Vec<EdgeIx> = Vec::new();
        for c in (a.1..=b.1).flat_map(|y| (a.0..=b.0).map(move |x| (x, y))) {
            near.extend(self.walkers.cells.get(&c).into_iter().flatten());
        }
        near.sort_unstable();
        near.dedup();
        // Activity changes slowly from place to place.
        let mut known: FxHashMap<(i32, i32), (f64, f64)> = FxHashMap::default();
        let mut ways = Vec::new();
        for ix in near {
            let e = &g.edges[ix.ix()];
            let middle = xy(e.points[e.points.len() / 2]);
            if middle.distance(center) > RANGE {
                continue;
            }
            let (few, many) = *known
                .entry(cell(middle))
                .or_insert_with(|| [0.0, 1.0].map(|s| self.people_near(middle, s).0).into());
            let people = few + (many - few) * self.share(world, ix);
            let whole = length(&beside(&g, Road::new(ix, true), 0.0));
            let sides: &[f64] = if foot(e.class) { &[0.0] } else { &[1.0, -1.0] };
            for &side in sides {
                if side == 0.0 || sidewalk(&g, ix, side) {
                    ways.push(Way {
                        edge: ix,
                        side,
                        wanted: whole / 1000.0 * people * self.config.density,
                    });
                }
            }
        }
        self.walkers.ways = ways;
        let mut cuts = std::mem::take(&mut self.walkers.shortcuts);
        for c in &mut cuts {
            self.lay(world, c);
        }
        self.walkers.shortcuts = cuts;
    }

    /// Puts a shortcut on the ground, and counts the people for it.
    fn lay(&self, world: &World, c: &mut Shortcut) {
        /// Meters from the end to a walk.
        const REACH: f64 = 10.0;
        c.way.clear();
        c.wanted = 0.0;
        let points: Vec<DVec2> = c.points.iter().map(|p| DVec2::from_array(*p)).collect();
        let n = points.len();
        let middle = points[n / 2];
        let date = self.day.date;
        let shut = c.shut.as_ref();
        if shut.is_some_and(|s| within(s, (date.month(), date.day()))) {
            return;
        }
        if n < 3 || middle.distance(self.focus.truncate()) > RANGE {
            return;
        }
        let (last, reach) = if c.through {
            (n - 2, 60.0)
        } else {
            (n - 1, REACH)
        };
        let Some((edge, side, at)) = self.walk_by(points[last], reach) else {
            return;
        };
        let line = beside(&self.streets.graph, Road::new(edge, true), side);
        let mut z = spot(&line, at).z;
        let mut way: Vec<DVec3> = points.iter().map(|p| p.extend(z)).collect();
        for p in way[1..=last].iter_mut().rev() {
            z = world.ground_within(p.truncate(), z, 2.0).map_or(z, |h| h.z);
            p.z = z;
        }
        // Floors are level with the walk in front.
        way[0].z = way[1].z;
        way[n - 1].z = way[last].z;
        c.joins = (!c.through).then_some((edge, side, at));
        c.wanted = length(&way) / 1000.0 * self.people_near(middle, 1.0).0 * self.config.density;
        c.way = way;
    }

    fn populate_walks(&mut self, world: &World) {
        let wanted: f64 = self.walkers.ways.iter().map(|w| w.wanted).sum();
        let near = |d: &&Door| d.foot.distance(self.focus) < RANGE && d.open(self.time);
        let doors: Vec<Door> = self.walkers.doors.iter().filter(near).copied().collect();
        let customers = doors.len() as f64 * 0.3 * self.mood() * self.config.density;
        let across: f64 = self.walkers.shortcuts.iter().map(|c| c.wanted).sum();
        let target = (wanted + customers + across).round() as usize;
        let target = target.min(self.config.walkers);
        let opening = self.opening();
        let mut rng = self.rng(("walkers", self.ticks));
        for k in 0..self.walkers.shortcuts.len() {
            self.send_across(world, &mut rng, k);
        }
        let tries = if opening { target * 3 } else { 14 };
        let g = self.streets.graph.clone();
        for _ in 0..tries {
            if self.walkers.list.len() >= target {
                return;
            }
            if !doors.is_empty() && rng.random_bool(if opening { 0.2 } else { 0.5 }) {
                if opening || self.time >= self.walkers.leaves {
                    let door = doors[rng.random_range(0..doors.len())];
                    self.come_out(world, &mut rng, door);
                }
                continue;
            }
            let mut pick = rng.random_range(0.0..1.0) * wanted;
            let Some((edge, side)) = self.walkers.ways.iter().find_map(|w| {
                pick -= w.wanted;
                (pick <= 0.0).then_some((w.edge, w.side))
            }) else {
                return;
            };
            let e = &g.edges[edge.ix()];
            let line = beside(&g, Road::new(edge, true), side);
            let whole = length(&line);
            // Nobody starts out in the middle of a street.
            let street = |n: NodeIx| {
                let edges = &g.nodes[n.ix()].edges;
                edges.iter().any(|e| drivable(g.edges[e.ix()].class))
            };
            let room = |n: NodeIx| if street(n) { 14.0 } else { 0.0 };
            let (low, high) = (room(e.from), whole - room(e.to));
            if high < low + 0.5 {
                continue;
            }
            let at = rng.random_range(low..high);
            let ahead = rng.random_bool(0.5);
            let spot = spot(&line, at);
            let gap = spot.distance(self.focus);
            let q = spot.truncate();
            let taken = |v: &crate::vehicle::Vehicle| {
                v.front().distance_squared(spot) < 150.0 * 150.0
                    && v.sections.iter().any(|s| s.rect().contains(q, 1.0))
            };
            if self.vehicles.iter().any(taken) {
                continue;
            }
            if gap > RANGE || !opening && gap < HIDDEN {
                continue;
            }
            self.spawn_party(world, &mut rng, edge, side, at, ahead, spot.truncate());
        }
    }

    /// Sends people over a shortcut from the doors now and then, and puts some
    /// all along at the start.  Others turn off from the walks.
    fn send_across(&mut self, world: &World, rng: &mut Pcg32, k: usize) {
        /// People in a party, on average.
        const PARTY: f64 = 1.4;
        let opening = self.opening();
        let c = &mut self.walkers.shortcuts[k];
        if c.wanted <= 0.0 || !opening && self.time < c.next {
            return;
        }
        let (joins, through, spread) = (c.joins, c.through, c.spread);
        let parties = c.wanted / PARTY;
        // Half of the people walk the other way.
        let share = if through { 1.0 } else { 0.5 };
        let pause = length(&c.way) / 1.3 / (parties * share);
        c.next = self.time + pause * rng.random_range(0.4..1.6);
        let count = if opening { parties.round() as usize } else { 1 };
        for _ in 0..count {
            if self.walkers.list.len() >= self.config.walkers {
                return;
            }
            let mut way = self.walkers.shortcuts[k].way.clone();
            let back = (opening || through) && rng.random_bool(0.5);
            if back {
                way.reverse();
            }
            let (kind, with) = self.stroller(rng, way[1].truncate());
            let kind = match kind {
                WalkerKind::Jogger => WalkerKind::Adult,
                k => k,
            };
            let with = if with == With::Dog { With::Alone } else { with };
            let mut m = self.mind(rng, kind, with);
            m.roams = m.roams.clamp(-spread, spread);
            way.into_iter().for_each(|p| m.push(p));
            let end = m.end();
            if through || !back {
                m.level[0] = m.along[1];
            }
            if through || back {
                m.level[1] = m.along[m.along.len() - 2];
            }
            if opening {
                m.s = rng.random_range(0.0..end);
            } else {
                // Through the middle of the door.
                m.shift = -m.aside;
            }
            if let Some((edge, side, at)) = joins.filter(|_| !back) {
                let ahead = rng.random_bool(0.5);
                self.set_out(&mut m, world, edge, side, at, ahead);
                if m.crosses.iter().any(|c| c.from < end + 1.0) {
                    continue;
                }
            }
            self.set_off(world, rng, m, kind, with, 1.0);
        }
    }

    /// The walk which passes within `reach` of a place: the way, the side, and
    /// meters along.
    fn walk_by(&self, p: DVec2, reach: f64) -> Option<(EdgeIx, f64, f64)> {
        let mut best = None;
        let mut least = reach;
        for w in &self.walkers.ways {
            let line = beside(&self.streets.graph, Road::new(w.edge, true), w.side);
            let mut done = 0.0;
            for s in line.windows(2) {
                let (a, d) = (s[0].truncate(), (s[1] - s[0]).truncate());
                let len = d.length().max(1e-6);
                let f = ((p - a).dot(d) / (len * len)).clamp(0.0, 1.0);
                let gap = (a + d * f).distance(p);
                if gap < least {
                    least = gap;
                    best = Some((w.edge, w.side, done + f * len));
                }
                done += len;
            }
        }
        best
    }

    /// Sends a customer out of a shop, or puts one beside the door where nobody
    /// sees that.
    fn come_out(&mut self, world: &World, rng: &mut Pcg32, door: Door) {
        /// Meters from the door to the place of those who stay outside, past
        /// planters.
        const BESIDE: f64 = 2.6;
        let opening = self.opening();
        let stays = opening || rng.random_bool(if door.smokers { 0.5 } else { 0.1 });
        let unseen = opening || door.foot.distance(self.focus) > HIDDEN;
        let Some((edge, side, at)) = self.walk_by(door.foot.truncate(), 8.0) else {
            return;
        };
        let bags = !stays && !door.smokers && rng.random_bool(0.35);
        let with = if bags { With::Groceries } else { With::Alone };
        let mut m = self.mind(rng, WalkerKind::Adult, with);
        m.push(door.inside());
        m.push(door.foot);
        let along = DVec2::from_angle(door.heading).perp();
        let spot = grounded(world, door.foot - (along * BESIDE).extend(0.0));
        let company = stays && rng.random_bool(0.5);
        if stays {
            let taken = |w: &Walker| w.position.distance(spot) < 1.5;
            if self.walkers.list.iter().any(taken) {
                return;
            }
            m.push(spot);
            let doing = if door.smokers && rng.random_bool(0.7) {
                Doing::Smoke
            } else if company {
                Doing::Talk
            } else {
                Doing::Phone
            };
            m.pause = Some(Pause {
                at: m.end() - 0.05,
                seconds: rng.random_range(60.0..400.0),
                doing,
            });
        }
        m.level[0] = m.end();
        // Through the middle of the door.
        m.shift = -m.aside;
        let ahead = rng.random_bool(0.5);
        self.set_out(&mut m, world, edge, side, at, ahead);
        let clear = m.level[0] + 1.0;
        if m.end() < clear || m.crosses.iter().any(|c| c.from < clear) {
            return;
        }
        if let Some(p) = m.pause.filter(|_| unseen) {
            m.s = p.at;
        }
        let presence = if opening || !unseen { 1.0 } else { 0.0 };
        let leader = self.admit(world, m, WalkerKind::Adult, with, rng.random(), presence);
        if company {
            self.join(world, rng, leader, WalkerKind::Adult, 0, presence);
        }
        self.walkers.leaves = self.time + rng.random_range(2.0..9.0);
    }

    /// Adds companion `k` of a `leader`.
    fn join(
        &mut self,
        world: &World,
        rng: &mut Pcg32,
        leader: WalkerId,
        kind: WalkerKind,
        k: usize,
        presence: f64,
    ) {
        let mut m = self.mind(rng, kind, With::Alone);
        let (back, beside) = if k == 0 {
            (rng.random_range(-0.2..0.3), 0.75)
        } else {
            (rng.random_range(0.9..1.3), 0.35)
        };
        m.leader = Some((leader, back, beside));
        let l = self.walkers.find(leader).expect("the leader is there");
        let l = &self.walkers.minds[l];
        m.path = l.path.clone();
        m.along = l.along.clone();
        m.s = l.s;
        self.admit(world, m, kind, With::Alone, rng.random(), presence);
    }

    /// Someone who fits the place and the hour.
    fn stroller(&self, rng: &mut Pcg32, spot: DVec2) -> (WalkerKind, With) {
        let (people, students) = self.people_near(spot, 1.0);
        let hour = (self.time / 3600.0).rem_euclid(24.0);
        let busy = people > 22.0;
        let work = self.weekday() && (7.0..19.0).contains(&hour);
        let jog = if (6.0..9.0).contains(&hour) || (17.0..20.0).contains(&hour) {
            0.1
        } else {
            0.04
        };
        let roll: f64 = rng.random_range(0.0..1.0);
        let kind = if rng.random_bool(students.clamp(0.0, 0.9)) {
            WalkerKind::Student
        } else if roll < if busy { jog * 0.3 } else { jog } {
            WalkerKind::Jogger
        } else if work && roll > 0.98 {
            WalkerKind::ConstructionWorker
        } else if work && busy && roll > 0.65 {
            WalkerKind::OfficeWorker
        } else {
            WalkerKind::Adult
        };
        let coffee = if hour < 11.0 { 0.14 } else { 0.06 };
        let dogs = if busy { 0.03 } else { 0.16 };
        let roll: f64 = rng.random_range(0.0..1.0);
        let with = match kind {
            WalkerKind::Adult | WalkerKind::Jogger if roll < dogs => With::Dog,
            WalkerKind::Adult if roll < dogs + 0.02 => With::Stroller,
            WalkerKind::Adult if roll < dogs + 0.045 => With::Cane,
            _ if roll > 0.997 => With::WhiteCane,
            _ if roll > 0.99 => With::ManualWheelchair,
            _ if roll > 0.984 => With::PowerWheelchair,
            WalkerKind::Jogger | WalkerKind::Child => With::Alone,
            _ if roll > 0.984 - coffee => With::Cup,
            WalkerKind::Adult if roll > 0.86 => With::Groceries,
            WalkerKind::Adult if roll > 0.84 => With::Cart,
            _ if roll > 0.76 => With::Tote,
            _ => With::Alone,
        };
        (kind, with)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_party(
        &mut self,
        world: &World,
        rng: &mut Pcg32,
        edge: EdgeIx,
        side: f64,
        at: f64,
        ahead: bool,
        spot: DVec2,
    ) {
        let (kind, with) = self.stroller(rng, spot);
        let mut m = self.mind(rng, kind, with);
        self.set_out(&mut m, world, edge, side, at, ahead);
        let in_street = m.crosses.first().is_some_and(|c| c.from < 0.7);
        if m.path.len() < 2 || in_street {
            return;
        }
        let presence = if self.opening() { 1.0 } else { 0.0 };
        self.set_off(world, rng, m, kind, with, presence);
    }

    /// Adds someone, often with company.
    fn set_off(
        &mut self,
        world: &World,
        rng: &mut Pcg32,
        mut m: Mind,
        kind: WalkerKind,
        with: With,
        presence: f64,
    ) {
        let alone = kind == WalkerKind::Jogger || rng.random_bool(0.68);
        if !alone && rng.random_bool(0.7) {
            m.habit = Doing::Talk;
        }
        let leader = self.admit(world, m, kind, with, rng.random(), presence);
        if alone {
            return;
        }
        let more = if rng.random_bool(0.25) { 2 } else { 1 };
        let family = kind == WalkerKind::Adult && rng.random_bool(0.2);
        for k in 0..more {
            let kind = if family && k + 1 == more {
                WalkerKind::Child
            } else {
                kind
            };
            self.join(world, rng, leader, kind, k, presence);
        }
    }
}

/// The place `at` meters along a line.
fn spot(line: &[DVec3], at: f64) -> DVec3 {
    let mut done = 0.0;
    for w in line.windows(2) {
        let step = w[0].truncate().distance(w[1].truncate());
        if at <= done + step {
            return w[0].lerp(w[1], (at - done) / step.max(1e-6));
        }
        done += step;
    }
    line[0]
}

/// Where the pavement around a path ends, going from `at` in steps of `step`
/// meters.  At a round corner, the pavement reaches farther than the lanes.
fn curb(m: &Mind, world: &World, at: f64, step: f64) -> f64 {
    let paved = |s: &f64| {
        let p = m.at(*s).0;
        let hit = world.ground_within(p.truncate(), p.z, 1.2);
        hit.is_some_and(|h| matches!(h.ground, Ground::Road(_) | Ground::Gutter | Ground::BusPad))
    };
    // What goes on is a parking lot, or a street without a curb.
    let ends = (1..=16).map(|k| at + step * k as f64);
    let mut inside = ends.take_while(|s| (0.0..=m.end()).contains(s));
    inside.find(|s| !paved(s)).unwrap_or(at)
}

/// Moves over for whoever is slower ahead, and finds a free spot at a curb.
fn keep_apart(k: usize, list: &[Walker], minds: &mut [Mind]) {
    let (w, axis) = (&list[k], DVec2::from_angle(list[k].heading));
    let (mut left, mut crowd) = (0.0f64, false);
    for (i, o) in list.iter().enumerate() {
        let r = (o.position - w.position).truncate();
        if i == k || r.length_squared() > 9.0 {
            continue;
        }
        let (gap, side) = (r.dot(axis), axis.perp_dot(r));
        if gap <= 0.0 || side.abs() > 0.7 {
            continue;
        }
        if o.gait == Gait::Waiting {
            crowd |= gap < 0.9;
        } else if o.velocity().dot(axis) < w.speed - 0.05 {
            left = if side > 0.0 { -0.7 } else { 0.7 };
        }
    }
    let m = &mut minds[k];
    if w.speed == 0.0 && m.pause.is_some() {
        return;
    }
    if crowd && w.gait != Gait::Waiting && m.back < 4.0 {
        m.back += 0.6;
    }
    if m.crosses.iter().all(|c| c.from > m.s || c.to < m.s) {
        let fits = |d: f64| (m.room[0]..=m.room[1]).contains(&(m.aside + d));
        m.detour = if fits(left) || !fits(-left) {
            left
        } else {
            -left
        };
    }
}
