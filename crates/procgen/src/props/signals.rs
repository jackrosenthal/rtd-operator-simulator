//! Traffic signals: a pole at the far right corner of each approach, with a
//! mast arm over the approach's lanes.

use std::sync::LazyLock;

use glam::{Vec2, Vec3};
use rtd_core::assets;
use rtd_core::geo::project;
use rtd_core::signals::{Priority, SignalFacts};
use rtd_core::world::{Control, EdgeIx, LaneKind, RoadClass, RoadGraph, TURN_LEFT, TURN_THROUGH};
use serde::Deserialize;

use super::items::{self, BLACK, BRONZE, COLFAX, DARK_GREEN, Item, LENS, Lens};
use super::regulatory::{self, Regulatory};
use super::{Movement, SignalHead, Site, road_light, signs, tone};
use crate::buildings::district::{District, district, in_boulder};
use crate::kit::{Frame, Rng};
use crate::palette::Font;
use crate::stations::boulder;
use crate::streets::Streets;

/// Meters from the bars of a bus priority signal to the next head, and from the
/// pole to the bars, with room for the sign.
const BARS: f32 = 1.6;
const SIGN: f32 = 1.2;

/// What photos show on a pole of `assets/network/signals.toml`, which explains
/// the fields.
#[derive(Deserialize)]
struct Mast {
    pole: [f64; 2],
    facing: f32,
    #[serde(default)]
    heads: Vec<f32>,
    #[serde(default)]
    signs: Vec<(f32, Regulatory)>,
    #[serde(default)]
    low: Vec<Low>,
    lamps: Option<u8>,
}

/// On the pole, below the arm.
#[derive(Deserialize)]
struct Low {
    facing: f32,
    #[serde(default)]
    head: bool,
    #[serde(default)]
    signs: Vec<Regulatory>,
}

/// Unit vector of a compass direction.
pub(super) fn compass(degrees: f32) -> Vec2 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Vec2::new(sin, cos)
}

impl Mast {
    fn at(pole: Vec2, facing: Vec2) -> Option<&'static (Vec2, Self)> {
        #[derive(Deserialize)]
        struct File {
            signal: Vec<Mast>,
        }
        static MASTS: LazyLock<Vec<(Vec2, Mast)>> = LazyLock::new(|| {
            let file: File = assets::load("network/signals.toml").expect("shipped poles are valid");
            let shown = file.signal.into_iter().filter(|m| !m.heads.is_empty());
            shown
                .map(|m| (project(m.pole[0], m.pole[1]).as_vec2(), m))
                .collect()
        });
        MASTS.iter().find(|(p, m)| {
            /// Meters by which a pole may move aside to clear the pavement.
            const MOVED: f32 = 4.0;
            p.distance(pole) < MOVED && compass(m.facing).dot(facing) > 0.95
        })
    }
}

/// The arrow which all lenses of a head show.
#[derive(Clone, Copy, PartialEq)]
enum Arrow {
    Left,
    Up,
}

/// Traffic that enters a junction on one edge.
pub struct Approach {
    pub edge: EdgeIx,
    /// End of the approach's centerline.
    pub end: Vec2,
    /// Unit direction of travel.
    pub dir: Vec2,
    pub class: RoadClass,
    pub name: Option<u32>,
    /// Meters right of the centerline, the lane's kind, and turns.
    pub lanes: Vec<(f32, LaneKind, u8)>,
    /// Buses have a priority signal.
    pub bus_signal: bool,
}

/// Approaches of every signalized junction, with the junction's center.
pub struct Signalized {
    pub center: Vec2,
    pub approaches: Vec<Approach>,
}

pub fn signalized(roads: &RoadGraph) -> Vec<Signalized> {
    static BUS_SIGNALS: LazyLock<Vec<Priority>> = LazyLock::new(|| SignalFacts::load().bus_signals);
    roads
        .junctions
        .iter()
        .filter(|j| j.control == Control::Signal)
        .map(|j| {
            let mut approaches: Vec<Approach> = Vec::new();
            // One-way streets which only lead away count, too.
            let mut names: Vec<&str> = Vec::new();
            for &n in &j.nodes {
                for &e in &roads.nodes[n.ix()].edges {
                    let edge = &roads.edges[e.ix()];
                    let inside = j.nodes.contains(&edge.from) && j.nodes.contains(&edge.to);
                    if inside || edge.class > RoadClass::Busway || edge.points.len() < 2 {
                        continue;
                    }
                    names.extend(edge.name.map(|n| roads.names[n as usize].as_str()));
                    let forward = edge.to == n;
                    let p = |i: usize| Vec2::new(edge.points[i][0], edge.points[i][1]);
                    let last = edge.points.len() - 1;
                    let (end, before) = if forward {
                        (p(last), p(last - 1))
                    } else {
                        (p(0), p(1))
                    };
                    let sign = if forward { 1.0 } else { -1.0 };
                    let lanes: Vec<_> = edge
                        .lanes
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| {
                            l.forward == forward
                                && matches!(
                                    l.kind,
                                    LaneKind::Drive | LaneKind::Bus | LaneKind::Express
                                )
                        })
                        .map(|(i, l)| (edge.lane_offset(i) * sign, l.kind, l.turns))
                        .collect();
                    if lanes.is_empty() {
                        continue;
                    }
                    approaches.push(Approach {
                        edge: e,
                        end,
                        dir: (end - before).normalize_or(Vec2::X),
                        class: edge.class,
                        name: edge.name,
                        lanes,
                        bus_signal: false,
                    });
                }
            }
            if let Some(place) = BUS_SIGNALS.iter().find(|p| p.names(&names)) {
                for a in &mut approaches {
                    a.bus_signal = place.serves(a.dir.as_dvec2());
                }
            }
            Signalized {
                center: Vec2::new(j.center[0], j.center[1]),
                approaches,
            }
        })
        .collect()
}

/// Meters from the foot of a pole up to the underside of a railway bridge over
/// the pole or the `arm` which runs along `out`.
fn under_bridge(streets: &Streets, at: Vec3, out: Vec2, arm: f32) -> Option<f32> {
    /// Rail to underside, and middle of a track to the bridge's edge.
    const DECK: f32 = 1.3;
    const HALF: f32 = 4.0;
    let steps = (arm / 2.0).ceil();
    (0..=steps as u32)
        .map(|i| at.truncate() + out * arm * i as f32 / steps)
        .flat_map(|p| streets.tracks(p, HALF))
        .map(|t| t.point.z - at.z)
        .filter(|up| (3.0..12.0).contains(up))
        .min_by(f32::total_cmp)
        .map(|up| up - DECK)
}

/// The junction and the traffic which a pole at `q` serves.
fn serves(streets: &Streets, q: Vec2, heading: f32) -> Option<(&Signalized, &Approach)> {
    let travel = -Vec2::from_angle(heading);
    let junction = streets.signalized(q, 45.0)?;
    Some((junction, toward(junction, q, travel)?))
}

/// The approach to a pole at `q` for traffic which runs along `travel`.
fn toward(junction: &Signalized, q: Vec2, travel: Vec2) -> Option<&Approach> {
    let approaches = junction.approaches.iter();
    let facing = approaches.filter(|a| a.dir.dot(travel) > 0.8);
    facing.min_by(|a, b| {
        let miss = |a: &Approach| (a.end - q).perp_dot(travel).abs() - 20.0 * a.dir.dot(travel);
        miss(a).total_cmp(&miss(b))
    })
}

/// Whether street lights hang on a pole which serves `approach`.
fn lamps(mast: Option<&Mast>, approach: &Approach) -> bool {
    let count = mast.and_then(|m| m.lamps);
    count.map_or(approach.class <= RoadClass::Tertiary, |n| n > 0)
}

/// Whether a pole at `q` carries a street light.
pub(super) fn lit(streets: &Streets, q: Vec2, heading: f32) -> bool {
    let mast = Mast::at(q, Vec2::from_angle(heading)).map(|m| &m.1);
    serves(streets, q, heading).is_some_and(|(_, a)| lamps(mast, a))
}

pub(super) fn signal(s: &mut Site, at: Vec3, heading: f32) {
    let q = at.truncate();
    let travel = -Vec2::from_angle(heading);
    let right = -travel.perp();
    let Some((junction, approach)) = serves(s.streets, q, heading) else {
        return;
    };
    let mast = Mast::at(q, -travel).map(|m| &m.1);
    // Meters from the pole along the arm to a lane.
    let along = |offset: f32| -(approach.end - approach.dir.perp() * offset - q).dot(right);
    let mut through: Vec<f32> = Vec::new();
    let mut left: Vec<f32> = Vec::new();
    for &(offset, kind, turns) in &approach.lanes {
        if kind == LaneKind::Bus && approach.lanes.len() > 1 {
            continue;
        }
        if turns & TURN_LEFT != 0 && turns & TURN_THROUGH == 0 {
            left.push(along(offset));
        } else {
            through.push(along(offset));
        }
    }
    through.sort_by(f32::total_cmp);
    left.sort_by(f32::total_cmp);
    if through.is_empty() {
        through.append(&mut left);
    }
    // Two heads for the street, over the outer lanes, and one arrow.
    let mut heads: Vec<(f32, Option<Arrow>)> = Vec::new();
    match through[..] {
        [one] => heads.push((one, None)),
        [first, .., last] => heads.extend([(first, None), (last, None)]),
        [] => {}
    }
    // Some measured poles stand left of the street.
    let mirrored = mast.is_some() && through.iter().chain(&left).sum::<f32>() < 0.0;
    let out = if mirrored { right } else { -right }.extend(0.0);
    if !left.is_empty() {
        let middle = left.iter().sum::<f32>() / left.len() as f32;
        heads.push((middle, Some(Arrow::Left)));
    }
    heads.iter_mut().for_each(|h| h.0 = h.0.clamp(1.2, 21.0));
    heads.dedup_by(|a, b| (a.0 - b.0).abs() < 1.4);
    let special = boulder::arm(q, travel);
    if let Some(a) = special.filter(|a| !a.heads.is_empty()) {
        heads = a.heads.iter().map(|&d| (d, None)).collect();
    }
    if let Some(m) = mast {
        heads = m.heads.iter().map(|&d| (d, Some(Arrow::Up))).collect();
    }
    // The bars hang on the right of the other heads, with the sign beside them.
    let bars = approach.bus_signal.then(|| {
        let first = heads.iter().fold(f32::INFINITY, |m, h| m.min(h.0));
        let short = (BARS + SIGN - first).max(0.0);
        heads.iter_mut().for_each(|h| h.0 += short);
        first + short - BARS
    });
    let signs = match (mast, special) {
        (Some(m), _) => &m.signs[..],
        (None, Some(a)) => a.signs,
        (None, None) => &[],
    };
    let arm = heads.iter().fold(2.5f32, |m, h| m.max(h.0)) + 0.6;
    let arm = signs.iter().fold(arm, |m, s| m.max(s.0 + 0.5));

    let place = district(q);
    let downtown = matches!(
        place,
        District::Downtown | District::LoDo | District::UnionStation
    );
    let boulder = in_boulder(q);
    // Signs are green around the university.
    let blue = boulder && (place != District::Campus || special.is_some());
    let colfax = junction
        .approaches
        .iter()
        .any(|a| super::on_colfax(s, a.edge, q));
    let color = match place {
        _ if colfax => COLFAX,
        _ if boulder => BLACK,
        District::LoDo | District::UnionStation => DARK_GREEN,
        _ => BRONZE,
    };
    let pole = if downtown || boulder || colfax {
        s.lib.palette.painted(color)
    } else {
        items::galvanized()
    };
    let bridge = under_bridge(s.streets, at, out.truncate(), arm);
    let up = bridge.map_or(6.35, |b| (b - 1.2).min(6.35));
    // A low bridge leaves room for the head beside the pole only.
    let low = up < 4.6;
    let lit = lamps(mast, approach) && bridge.is_none();
    // A pair of lamps reaches out along the arm, and to the other side.
    let pair = mast.is_some_and(|m| m.lamps == Some(2));
    let ways: &[Vec3] = if pair {
        &[out, -out]
    } else {
        &[(-travel).extend(0.0)]
    };
    let top = match lit {
        true if pair => 11.5,
        true => 9.0,
        false => up.max(4.1) + 0.45,
    };
    let o = s.local(at);
    let tip = o + out * arm + Vec3::Z * (up + 0.25 + arm * 0.012);
    for (b, sides) in [(&mut s.near, 12), (&mut s.far, 4)] {
        b.tube(pole, o, o + Vec3::Z * 0.05, 0.3, 0.3, 4, true);
        b.tube(pole, o, o + Vec3::Z * top, 0.15, 0.1, sides, true);
        if !low {
            b.tube(pole, o + Vec3::Z * up, tip, 0.1, 0.055, sides.min(10), true);
        }
        if lit && colfax {
            let from = o + Vec3::Z * (top - 0.18);
            let pal = &s.lib.palette;
            items::slim_arm(b, pal, from, (-travel).extend(0.0), 2.7, sides > 4);
        } else if lit {
            for &way in ways {
                let from = o + Vec3::Z * (top - 0.5);
                let end = o + way * 2.2 + Vec3::Z * (top + 0.15);
                b.tube(pole, from, end, 0.045, 0.035, sides.min(8), false);
            }
        }
    }
    for &way in ways.iter().filter(|_| lit) {
        // The luminaire hangs over the intersection.
        let lamp = at + way * 2.4 + Vec3::Z * (top + 0.12);
        let f = Frame::facing(s.local(lamp), way.truncate().to_angle());
        let pal = &s.lib.palette;
        let shell = pal.painted(crate::kit::rgb(0x8d9193));
        for b in [&mut s.near, &mut s.far].into_iter().filter(|_| !colfax) {
            b.bar(shell, &f, -0.13, 0.13, 0.0, 0.09, -0.3, 0.35, 0);
        }
        let inward = Vec2::new(junction.center[0], junction.center[1]) - lamp.truncate();
        let color = tone(at.truncate(), Item::Cobra { tall: true });
        s.light(road_light(
            lamp - Vec3::Z * 0.05,
            top + 0.07,
            inward.to_angle(),
            color,
            2300.0,
            45.0,
        ));
    }

    let dark = !boulder && mast.is_none();
    let facing = Vec2::from_angle(heading).extend(0.0);
    for &(d, arrow) in heads.iter().filter(|_| !low) {
        let n = if arrow == Some(Arrow::Left) { 4.0 } else { 3.0 };
        let z = up + 0.25 + d * 0.012 - n * LENS / 2.0;
        let p = at + out * d + Vec3::Z * z + facing * 0.32;
        hang(s, p, heading, arrow, dark, approach.edge);
    }
    if let Some(d) = bars.filter(|_| !low) {
        let z = up + 0.25 + d * 0.012 - LENS;
        let p = at + out * d + Vec3::Z * z + facing * 0.32;
        s.add(Item::BusHead, p, heading);
        let lamps = [false, true].map(|vertical| {
            let i = s.add(Item::BusBar { vertical }, p, heading);
            s.out.instances[i].visible = !vertical;
            i
        });
        s.out.signals.push(SignalHead {
            edge: approach.edge,
            movement: Movement::Bus,
            facing: heading,
            lamps: lamps.into(),
        });
        let c = o + out * (d - 0.68) + facing * 0.16 + Vec3::Z * (up + 0.25);
        let f = Frame::facing(c, heading);
        regulatory::draw(&mut s.near, &s.lib.palette, &f, Regulatory::BusPriority);
    }
    // One more beside the pole, low enough to see from the stop line.
    if mast.is_none() {
        let p = at + Vec3::Z * 3.6 + facing * 0.34;
        hang(s, p, heading, None, dark, approach.edge);
    }
    for low in mast.map_or(&[][..], |m| &m.low[..]) {
        let way = compass(low.facing);
        let turned = way.to_angle();
        if let Some(a) = toward(junction, q, -way).filter(|_| low.head) {
            let p = at + Vec3::Z * 3.6 + way.extend(0.0) * 0.34;
            hang(s, p, turned, Some(Arrow::Up), dark, a.edge);
        }
        let mut z = 3.4;
        for &sign in &low.signs {
            let c = o + way.extend(0.0) * 0.18 + Vec3::Z * (z - sign.height() / 2.0);
            let f = Frame::facing(c, turned);
            regulatory::draw(&mut s.near, &s.lib.palette, &f, sign);
            z -= sign.height() + 0.05;
        }
    }

    for &(d, sign) in signs.iter().filter(|_| !low) {
        // A plate hangs below the sign.
        let drop = match sign {
            Regulatory::BikeAndBusExcepted => 0.6,
            _ => 0.0,
        };
        let c = o + out * d + facing * 0.14 + Vec3::Z * (up + 0.2 - drop);
        let f = Frame::facing(c, heading);
        regulatory::draw(&mut s.near, &s.lib.palette, &f, sign);
    }

    if let Some(sign) = special.and_then(|a| a.low) {
        let left = -right;
        let c = o + left.extend(0.0) * 0.2 + Vec3::Z * 2.2;
        let f = Frame::facing(c, left.y.atan2(left.x));
        regulatory::draw(&mut s.near, &s.lib.palette, &f, sign);
    }

    // Walk signals toward both crosswalks.
    let crossed = [(-right, approach.edge), (-travel, cross(junction, travel))];
    for (dir, edge) in crossed.into_iter().filter(|_| mast.is_none()) {
        walk(s, at, dir, edge);
    }

    // The cross street's name, over the lanes.
    let other = cross(junction, travel);
    if !low
        && mast.is_none()
        && special.is_none_or(|a| a.heads.is_empty())
        && let Some(name) = s.input.roads.edges[other.ix()].name
    {
        let name = signs::blade_name(&s.input.roads.names[name as usize]);
        let height = 0.46;
        let pal = &s.lib.palette;
        let w = pal.text_width(Font::Highway, 0.24, &name) + 0.3;
        let mut hung: Vec<(f32, f32)> = heads.iter().map(|h| (h.0 - 0.45, h.0 + 0.45)).collect();
        // With their sign.
        hung.extend(bars.map(|d| (d - 1.0, d + 0.4)));
        let d = beside(hung, w, arm + 0.5);
        // Where the arm has no room, the pole carries the sign.
        if d.is_some() || top > up + 1.0 {
            let (d, z) = d.map_or((0.0, up + 0.5), |d| (d, up - 0.32));
            let c = o + out * d + facing * 0.18 + Vec3::Z * z;
            let f = Frame::facing(c, heading);
            signs::blade(&mut s.near, pal, &f, &name, w, height, 0.24, blue);
            s.far.panel(
                signs::green(pal, blue),
                &f,
                [-w / 2.0, 0.0, w / 2.0, height],
                0.0,
            );
        }
    }
    // One cabinet serves the intersection.
    if Rng::at(q.x, q.y).chance(0.25) {
        let places = [(1.6, 1.2), (2.4, 1.6), (3.2, 0.0), (3.2, 2.4), (0.0, 3.2)];
        let place = places
            .map(|(r, t)| q + right * r + travel * t)
            .into_iter()
            .filter(|p| s.streets.clearance(*p) > 0.8)
            .find_map(|p| s.footing(p, at.z, 0.8));
        if let Some(g) = place {
            s.add(Item::CabinetTall, g, heading + std::f32::consts::PI);
        }
    }
}

/// Middle of a sign `w` wide on an arm, in the free stretch closest to the pole
/// and next to what hangs there.
fn beside(mut hung: Vec<(f32, f32)>, w: f32, end: f32) -> Option<f32> {
    hung.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut from = 0.3;
    for (a, b) in hung {
        if a - from >= w {
            return Some(a - w / 2.0);
        }
        from = b.max(from);
    }
    (end - from >= w).then_some(from + w / 2.0)
}

/// Signal for people, on the side of a pole which `dir` points to.
pub(super) fn walk(s: &mut Site, pole: Vec3, dir: Vec2, edge: EdgeIx) {
    let h = dir.to_angle();
    let p = pole + dir.extend(0.0) * 0.34 + Vec3::Z * 2.45;
    s.add(Item::WalkHead, p, h);
    let hand = s.add(Item::Hand, p, h);
    let person = s.add(Item::Person, p, h);
    let count = s.add(Item::Countdown(12), p, h);
    for i in [person, count] {
        s.out.instances[i].visible = false;
    }
    s.out.signals.push(SignalHead {
        edge,
        movement: Movement::Walk,
        facing: h,
        lamps: vec![hand, person, count],
    });
}

/// An approach that crosses `travel`.
fn cross(j: &Signalized, travel: Vec2) -> EdgeIx {
    j.approaches
        .iter()
        .min_by(|a, b| {
            let d = |a: &Approach| a.dir.dot(travel).abs();
            d(a).total_cmp(&d(b))
        })
        .map_or(EdgeIx(0), |a| a.edge)
}

/// Head with the bottom at `p`, showing red.
fn hang(s: &mut Site, p: Vec3, heading: f32, arrow: Option<Arrow>, dark: bool, edge: EdgeIx) {
    let left = arrow == Some(Arrow::Left);
    s.add(Item::Head { left, dark }, p, heading);
    let lenses: &[Lens] = match arrow {
        Some(Arrow::Left) => &[
            Lens::RedLeft,
            Lens::YellowLeft,
            Lens::GreenLeft,
            Lens::YellowLeft,
        ],
        Some(Arrow::Up) => &[Lens::RedUp, Lens::YellowUp, Lens::GreenUp],
        None => &[Lens::Red, Lens::Yellow, Lens::Green],
    };
    let n = lenses.len();
    let lamps: Vec<usize> = lenses
        .iter()
        .enumerate()
        .map(|(i, &l)| {
            let z = (n as f32 - i as f32 - 0.5) * LENS;
            let k = s.add(Item::Lens(l), p + Vec3::Z * z, heading);
            s.out.instances[k].visible = i == 0;
            k
        })
        .collect();
    s.out.signals.push(SignalHead {
        edge,
        movement: if left {
            Movement::Left
        } else {
            Movement::Through
        },
        facing: heading,
        lamps,
    });
}
