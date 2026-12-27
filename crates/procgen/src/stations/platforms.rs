//! Rail platforms: the body, the yellow strip, canopies, high-block ramps,
//! and signs, in the style of the line.

use std::f32::consts::PI;

use glam::{Affine3A, DVec2, Vec2, Vec3};
use rtd_core::network::Mode;
use rtd_core::world::{Area, AreaKind, PropKind, RailKind, Tile};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;
use rtd_world::surface::{TileSurface, platform as shared};

use super::high_block::{Fold, HighBlock, LANE, RISE, Standing};
use super::{
    Call, Canopy, Service, Stop, canopies, commuter, freeride, grates, landing_roof, short_name,
    signs, stops, towers, union,
};
use crate::kit::{
    Builder, Color, Frame, Skin, WHITE, bounding_box, contains, edge_distance, polygon, rgb, ring,
    skip,
};
use crate::landmarks::convention;
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use crate::passage::Passage;
use crate::props::{Footprint, Item, PlatformHead, Ramp, Site, galvanized};
use crate::streets::{Streets, Track};

const YELLOW: Color = rgb(0xffd25a);
const BLACK: Color = rgb(0x1c1e20);
const DARK_GREEN: Color = rgb(0x1e3a34);
const SAGE: Color = rgb(0xb4c6bd);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Roof {
    /// Corrugated barrel vault between red arches with the station's name.
    Arch,
    /// A tall vault across two low ones, each under an arch with the name:
    /// the stations of the downtown loop and Welton Street.
    Crossed,
    /// Dark grid ceiling on round columns, under the Convention Center.
    Grid,
    /// Standing-seam gable.
    Gable,
    /// Thin flat slab, the whole platform long.
    Flat(Color),
    /// Flat deck with skylights, hung from masts.
    Hung,
    /// Another shape, from the lists of canopies.
    Other,
    /// Union Station's white strip on round columns, the whole platform long.
    Strip,
}

#[derive(Clone, Copy, Debug)]
struct Style {
    frame: Color,
    roof: Roof,
}

/// Panes of art glass in the wind screens.
const ART: [u32; 6] = [0x2f7fb8, 0x3fa7a0, 0xe0a030, 0xc8452e, 0x5a4a9a, 0x7fb04a];
const TEAL: [u32; 3] = [0x2c8c8c, 0x9ed0cc, 0xe8f0ee];

fn style(name: &str, commuter: bool, calls: &[Call]) -> Style {
    let on = |list: &[&str]| list.iter().any(|n| name.contains(n));
    let s = |frame, roof| Style { frame, roof };
    if on(&["Union Station"]) {
        return s(rgb(0xe9ebe9), Roof::Strip);
    }
    if on(&["Theatre District"]) {
        return s(rgb(0x3c3f3f), Roof::Grid);
    }
    if on(&[
        "Welton",
        "California",
        "Stout",
        "Downing",
        "Colfax at Auraria",
    ]) {
        return s(DARK_GREEN, Roof::Crossed);
    }
    let black = rgb(0x23272a);
    if on(&["Peoria", "Central Park"]) {
        return s(rgb(0x20332b), Roof::Other);
    }
    if commuter {
        return if on(&["Denver Airport"]) {
            s(rgb(0x8d9396), Roof::Flat(rgb(0xc6cacb)))
        } else {
            s(black, Roof::Other)
        };
    }
    if on(&["Yale", "Dayton", "Belleview", "Nine Mile", "Southmoor"]) {
        return s(rgb(0xe4e6e4), Roof::Hung);
    }
    if on(&[
        "Sky Ridge",
        "Ridgegate",
        "Lone Tree",
        "Wadsworth",
        "Colfax Station",
    ]) {
        return s(rgb(0xe4e6e4), Roof::Other);
    }
    if on(&["University of Denver"]) {
        return s(rgb(0x5a1f24), Roof::Gable);
    }
    if on(&["Florida", "Iliff", "2nd", "13th", "Fitzsimons", "Aurora"]) {
        return s(rgb(0x2b2422), Roof::Other);
    }
    let letters: Vec<&str> = calls.iter().map(|c| c.route.as_str()).collect();
    let serves = |r: &str| letters.contains(&r);
    if serves("W")
        && !on(&[
            "Auraria",
            "Union",
            "Empower",
            "Ball Arena",
            "Mile High",
            "Theatre",
        ])
    {
        return s(black, Roof::Gable);
    }
    if on(&[
        "Louisiana",
        "Colorado",
        "Orchard",
        "Arapahoe",
        "Dry Creek",
        "County Line",
        "Lincoln",
    ]) {
        return s(rgb(0x1f2a26), Roof::Gable);
    }
    s(DARK_GREEN, Roof::Arch)
}

/// Boarding edge: from `a` to `b` with the platform on the left.
struct Edge {
    a: Vec2,
    b: Vec2,
}

/// Draws a platform and everything there level, and then lays them on the
/// grade of the track.
pub(super) fn platform(s: &mut Site, deck: &shared::Deck) {
    let center = bounding_box(&deck.outline).0;
    let mark = (
        s.near.mark(),
        s.far.mark(),
        s.out.instances.len(),
        s.out.lights.len(),
        s.out.rests.len(),
        s.out.always.len(),
    );
    level(s, deck);
    let grade = deck.grade();
    let rise = |p: DVec2| grade.dot(p - center.as_dvec2());
    let origin = s.origin.truncate();
    let local = |p: Vec2| rise(p.as_dvec2() + origin) as f32;
    s.near.raise(mark.0, local);
    s.far.raise(mark.1, local);
    for i in &mut s.out.instances[mark.2..] {
        i.transform.position.z += rise(i.transform.position.truncate());
    }
    for r in &mut s.out.rests[mark.4..] {
        r.pos.z += rise(r.pos.truncate());
    }
    let lights = s.out.lights[mark.3..].iter_mut();
    for l in lights.chain(&mut s.out.always[mark.5..]) {
        l.position.z += rise(l.position.truncate());
    }
}

fn level(s: &mut Site, shared: &shared::Deck) {
    let outline = &shared.outline[..];
    let (center, axis, half) = bounding_box(outline);
    if half.x < 8.0 {
        return;
    }
    let tracks = s.streets.tracks(center, half.x.max(half.y) + 6.0);
    let Some(track) = tracks.first() else { return };
    let track = *track;
    let service = s.service;
    let crew = union::crew(center, half);
    let low = if crew {
        shared::COMMUTER_RAIL - 0.2
    } else {
        0.0
    };
    let top = (shared.height(center.as_dvec2()) - low) as f32;
    let ground = s
        .input
        .surface
        .below_decks(center.as_dvec2(), top.into(), 2.5)
        .map_or(track.point.z, |h| h.z as f32);
    let shift = s.origin.truncate().as_vec2();
    let oz = s.origin.z as f32;
    let foot = ground.min(top - 0.3);
    let edges = boarding(s.streets, outline);
    if edges.is_empty() && serves_buses(s, outline) {
        curbside(s, outline, track.point.z);
        return;
    }
    solid(s, outline, foot, top);
    if crew {
        crew_lamps(s, center, axis, half.x, top);
        return;
    }
    let joint = joint(&s.input.tile.areas, outline, &tracks);
    if let Some(j) = &joint {
        solid(s, &j.floor, foot, top + 0.03);
    }
    let tactile = Skin::new(Surface::TactilePaving.into(), YELLOW);
    for e in &edges {
        let (a, z) = (e.a - shift, e.b - shift);
        let inward = (z - a).normalize_or(Vec2::X).perp();
        let q = [a, z, z + inward * 0.6, a + inward * 0.6].map(|p| p.extend(top - oz + 0.008));
        for b in [&mut s.near, &mut s.far] {
            if freeride::platforms(center) {
                freeride::worn_strip(b, &s.lib.palette, q);
            } else {
                b.quad(tactile, q);
            }
        }
    }
    let Some(plan) = plan(service, shared, &edges) else {
        return;
    };
    let Plan {
        deck,
        style,
        name,
        calls,
        commuter,
        canopies: measured,
        mut rises,
    } = plan;
    let rail = if commuter && !matches!(style.roof, Roof::Flat(_)) {
        BLACK
    } else {
        style.frame
    };
    guard(s, &deck, &edges, joint.as_ref(), rail);
    let spine = joint.as_ref().map_or(0.0, |j| deck.seam(j));
    let large: Vec<Large> = (measured.iter())
        .map(|(w, c)| {
            let large = Large::new(w, *c, &name, spine, deck.toward);
            // Some reach across a track.
            match c.out {
                Some(out) if out < 0.0 => large,
                gap => large.beside_track(s, &deck, gap),
            }
        })
        .collect();
    for c in &large {
        large_canopy(s, &deck, c, style, &name, &calls);
    }
    let mut shades: Vec<Shade> = large.into_iter().map(|c| c.shade).collect();
    if commuter {
        for c in &service.canopies {
            for p in c.on(s.streets, outline) {
                shades.push(commuter_canopy(s, &deck, c, p, &name, &calls));
            }
        }
    }
    let along = matches!(
        style.roof,
        Roof::Crossed | Roof::Grid | Roof::Strip | Roof::Flat(_)
    );
    let island = joint.as_ref().and_then(|j| {
        let fits = |d: &&shared::Deck| {
            let step = d.height(center.as_dvec2()) - shared.height(center.as_dvec2());
            d.kind == shared.kind
                && step.abs() < 0.3
                && bounding_box(&d.outline).0 == j.center
                && !boarding(s.streets, &d.outline).is_empty()
        };
        let half = s.input.surface.decks.iter().find(fits)?;
        Some((j, half, deck.island(j)?))
    });
    // One half of an island furnishes both: the longer, or else the one to the
    // east.
    let other = island.is_some_and(|(j, ..)| {
        let rank = |c: Vec2, long: f32| [long, c.x, c.y];
        rank(center, half.x) < rank(j.center, j.half.x)
    });
    let (middle, wide) = island.map_or((0.0, half.y), |i| i.2);
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(u, v)| deck.at(u * half.x, middle + v * wide).truncate());
    let across = |rest: &shared::Deck| {
        let ways = service
            .rail(center, half.x + 40.0)
            .into_iter()
            .filter_map(|t| {
                let door = t.pos.truncate() - t.travel()? * 3.0;
                let way = Way::beyond(t, &deck, spine)?;
                contains(&rest.outline, door).then_some(Way { edge: wide, ..way })
            });
        ways.collect::<Vec<_>>()
    };
    let whole = island.map(|(_, rest, _)| Deck {
        outline: &corners,
        center: deck.at(0.0, middle).truncate(),
        half: Vec2::new(half.x, wide),
        both: true,
        ways: (deck.ways.iter())
            .map(|w| Way {
                edge: w.edge - middle * w.side,
                ..*w
            })
            .chain(across(rest))
            .collect(),
        ..deck.clone()
    });
    let whole = whole.as_ref().unwrap_or(&deck);
    if along && style.roof != Roof::Strip {
        canopies(s, &deck, style, &name, &calls);
    } else if along && !other {
        shades.extend(strip(s, whole, &calls).map(|half| Shade {
            middle: Vec2::new(0.0, middle),
            half,
        }));
    }
    Rise::center(&mut rises, spine);
    draw_rises(s, &deck, &rises);
    if joint.is_some() {
        for t in service.rail(center, half.x + 40.0) {
            let Some((w, block)) = Way::beyond(t, &deck, spine).zip(t.block.as_ref()) else {
                continue;
            };
            let island = block.canopies.iter().filter(|c| c.out.is_none());
            shades.extend(island.map(|c| Large::new(&w, *c, &name, spine, deck.toward).shade));
            let mut others = Rise::all(&w, block, &name);
            Rise::center(&mut others, spine);
            rises.append(&mut others);
        }
    }
    if !other {
        for shade in shades
            .iter_mut()
            .chain(rises.iter_mut().map(|r| &mut r.shade))
        {
            shade.middle.y -= middle;
        }
        furnish(s, whole, &shades, &rises, style, &name, &calls);
    }
    if !commuter {
        blocks(s, &deck, style, &name);
    }
    if style.roof == Roof::Crossed && !deck.both {
        divide(s, &deck, &name);
    }
}

/// What the signs, the shelters, and the ramps of a platform go by.
struct Plan<'a> {
    deck: Deck<'a>,
    style: Style,
    name: String,
    calls: Vec<Call>,
    commuter: bool,
    /// Canopies measured at this station, and the trains which their places
    /// count from.
    canopies: Vec<(Way, Canopy)>,
    rises: Vec<Rise>,
}

/// What stands over a way down from the platform.
struct Rise {
    shade: Shade,
    /// The end along the axis to which the frame points: 1 or -1.
    end: f32,
    /// `None` for a roof over stairs.
    tower: Option<towers::Kind>,
}

impl Rise {
    /// Moves all to the middle of a platform of two halves.
    fn center(list: &mut [Self], spine: f32) {
        for r in list {
            r.shade.middle.y += spine;
        }
    }

    fn all(w: &Way, block: &super::Block, name: &str) -> Vec<Self> {
        let along = |from: f32| w.end * (w.mark - from);
        let list = &block.towers;
        let middle = list.iter().map(|t| along(t.along)).sum::<f32>() / list.len().max(1) as f32;
        let kind = towers::Kind::of(name);
        let tower = list.iter().map(|t| Self {
            shade: Shade {
                middle: Vec2::new(along(t.along), w.side * t.out),
                half: kind.half(),
            },
            end: (along(t.along) - middle).signum(),
            tower: Some(kind),
        });
        let stairs = block.stairs.map(|[low, top]| Self {
            shade: Shade {
                middle: Vec2::new(along((low + top) / 2.0), 0.0),
                half: Vec2::new((top - low).abs() / 2.0, 2.35),
            },
            end: (along(top) - along(low)).signum(),
            tower: None,
        });
        tower.chain(stairs).collect()
    }
}

fn draw_rises(s: &mut Site, d: &Deck, rises: &[Rise]) {
    let frame = |middle: Vec2, end: f32| {
        let away = (d.axis * end).extend(0.0);
        let n = away.cross(Vec3::Z);
        Frame::facing(s.local(d.at(middle.x, middle.y)), n.y.atan2(n.x))
    };
    let link = match rises {
        [a, b, ..] if matches!(b.tower, Some(towers::Kind::Braced { .. })) => {
            let [a, b] = [a, b].map(|r| r.shade);
            let gap = (a.middle.x - b.middle.x).abs() / 2.0 - a.half.x;
            Some((frame((a.middle + b.middle) / 2.0, 1.0), gap))
        }
        _ => None,
    };
    let frames: Vec<Frame> = (rises.iter())
        .map(|r| frame(r.shade.middle, r.end))
        .collect();
    let pal = &s.lib.palette;
    for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
        for (r, f) in rises.iter().zip(&frames) {
            match r.tower {
                Some(kind) => towers::draw(b, pal, f, kind, fine),
                None => towers::stairs(b, pal, f, r.shade.half, fine),
            }
        }
        if let Some((f, gap)) = &link {
            towers::link(b, pal, f, *gap, fine);
        }
    }
}

/// Elevator towers and stairs, which people walk around.
pub(super) fn solids(
    tile: &Tile,
    shared: &shared::Deck,
    streets: &Streets,
    service: &Service,
) -> Vec<Obstacle> {
    let (center, _, half) = bounding_box(&shared.outline);
    let edges = boarding(streets, &shared.outline);
    if half.x < 8.0 || edges.is_empty() || union::crew(center, half) {
        return Vec::new();
    }
    let Some(Plan {
        deck, mut rises, ..
    }) = plan(service, shared, &edges)
    else {
        return Vec::new();
    };
    if rises.is_empty() {
        return Vec::new();
    }
    let tracks = streets.tracks(center, half.x.max(half.y) + 6.0);
    if let Some(j) = joint(&tile.areas, &shared.outline, &tracks) {
        Rise::center(&mut rises, deck.seam(&j));
    }
    let solid = |r: &Rise| {
        // The rails of stairs stand inside the roof.
        let (half, top) = match r.tower {
            Some(kind) => (r.shade.half, kind.height()),
            None => (r.shade.half - Vec2::new(0.8, 0.65), 1.1),
        };
        let radius = half.min_element();
        let long = if half.x > half.y {
            deck.axis
        } else {
            deck.toward
        };
        let [a, b] = [-1.0f32, 1.0].map(|k| {
            let p = deck.at(r.shade.middle.x, r.shade.middle.y).truncate();
            p + long * (k * (half.max_element() - radius))
        });
        let z = shared.height(a.midpoint(b).as_dvec2()) as f32;
        super::solid(a, b, radius, [z, z + top])
    };
    rises.iter().map(solid).collect()
}

/// `None` where no train stops.
fn plan<'a>(service: &Service, shared: &'a shared::Deck, edges: &[Edge]) -> Option<Plan<'a>> {
    let outline = &shared.outline[..];
    let (center, axis, half) = bounding_box(outline);
    let near = service.rail(center, half.x + 40.0);
    let commuter = shared.kind == RailKind::CommuterRail;
    let stop: &Stop = near.first()?;
    let mut calls: Vec<Call> = Vec::new();
    for t in &near {
        for c in &t.routes {
            if !calls.iter().any(|k| k.route == c.route) {
                calls.push(c.clone());
            }
        }
    }
    let name = short_name(&stop.name);
    let style = style(
        &stop.name,
        commuter || stop.mode == Mode::CommuterRail,
        &calls,
    );
    let both = edges.iter().any(|e| {
        let d = (e.b - e.a).normalize_or(axis);
        let across = d.perp();
        edges.iter().any(|f| (f.a - e.a).dot(across) > 2.0)
    });
    // `along` runs down the platform; `toward` points at the track, or at one
    // of the two.
    let toward = edges
        .first()
        .map_or(axis.perp(), |e| -(e.b - e.a).normalize_or(axis).perp());
    let toward = if toward.dot(axis.perp()) < 0.0 {
        -axis.perp()
    } else {
        axis.perp()
    };
    // The far platform's stop is nearer to that platform's track, and the
    // feed's records of whole stations give no true direction.
    let off = |t: &Stop| (t.pos.truncate() - center).dot(toward);
    let here =
        |t: &&Stop| !t.routes.is_empty() && (both || (-half.y..half.y + 3.0).contains(&off(t)));
    let close: Vec<&Stop> = near.iter().copied().filter(here).collect();
    let mut bounds: Vec<Bound> = Vec::new();
    for t in &close {
        let Some(way) = t.travel() else { continue };
        let side = if both { off(t).signum() } else { 1.0 };
        let same = |b: &&mut Bound| b.side == side && b.way.dot(way) > 0.0;
        if let Some(b) = bounds.iter_mut().find(same) {
            let more = t.routes.iter().filter(|c| !b.calls.contains(c));
            let more: Vec<Call> = more.cloned().collect();
            b.calls.extend(more);
            continue;
        }
        bounds.push(Bound {
            side,
            way,
            north: t.desc.contains("North") || t.desc.contains("East"),
            calls: t.routes.clone(),
        });
    }
    let measured: Vec<(Way, &Stop)> = (near.iter())
        .filter_map(|s| {
            let way = Way::measured(s, outline, (center, axis, half), toward, both, edges)?;
            Some((way, *s))
        })
        .collect();
    let list = |s: &Stop| {
        s.block
            .as_ref()
            .map_or_else(Vec::new, |b| b.canopies.clone())
    };
    let canopies = (measured.iter())
        .flat_map(|(w, s)| list(s).into_iter().map(|c| (*w, c)))
        .collect();
    let rises = (measured.iter())
        .filter_map(|(w, s)| Some(Rise::all(w, s.block.as_ref()?, &name)))
        .flatten()
        .collect();
    let measured: Vec<Way> = measured.into_iter().map(|m| m.0).collect();
    let ways = if !measured.is_empty() {
        measured
    } else if matches!(style.roof, Roof::Crossed | Roof::Grid) {
        Way::all(&close, (center, half), axis, toward, both)
    } else {
        Vec::new()
    };
    let deck = Deck {
        shared,
        outline,
        center,
        axis,
        half,
        toward,
        top: shared.height(center.as_dvec2()) as f32,
        both,
        ways,
        title: signs::title(&stop.name),
        bounds,
        signs: signs_of(
            &calls,
            commuter || stop.mode == Mode::CommuterRail,
            style.roof,
        ),
    };
    Some(Plan {
        deck,
        style,
        name,
        calls,
        commuter,
        canopies,
        rises,
    })
}

fn concrete(p: Vec2) -> Skin {
    if freeride::platforms(p) {
        return Skin::new(Surface::ConcreteRoad.into(), freeride::CONCRETE);
    }
    Skin::new(Surface::Sidewalk.into(), rgb(0xf6f4ee))
}

/// Solid deck, open for streets which pass below a viaduct.
fn solid(s: &mut Site, outline: &[Vec2], foot: f32, top: f32) {
    let o = s.origin.as_vec3();
    let local: Vec<Vec2> = outline.iter().map(|p| *p - o.truncate()).collect();
    // Joints run square to the track.
    let turn = bounding_box(outline).1.to_angle();
    let level: Vec<Vec2> = (local.iter())
        .map(|p| Vec2::from_angle(-turn).rotate(*p))
        .collect();
    let mut slab = Builder::new();
    let deck = top - o.z;
    let under = Passage::below(s.streets, local, s.origin, deck - 1.0);
    let bottom = union::roof(outline).map_or(foot - 1.2, |z| z.max(foot - 1.2));
    slab.slab(concrete(outline[0]), &polygon(&level), bottom - o.z, deck);
    for b in [&mut s.near, &mut s.far] {
        let from = b.vertex_count();
        b.merge(&slab, Affine3A::from_rotation_z(turn));
        if let Some(p) = &under {
            p.line(b);
            p.open(b, from);
        }
    }
}

/// Where a platform meets the other half of an island, which the map often has as
/// one platform for each track.
struct Joint {
    /// Fills the gap which the map leaves for an elevator or stairs.  Reaches from
    /// the middle of this half to the middle of the gap.
    floor: [Vec2; 4],
    gap: f32,
    /// Middle of the other half, and half of the size there.
    center: Vec2,
    half: Vec2,
}

fn joint(areas: &[Area], outline: &[Vec2], tracks: &[Track]) -> Option<Joint> {
    let (center, axis, half) = bounding_box(outline);
    let across = axis.perp();
    areas.iter().find_map(|a| {
        if a.kind != AreaKind::Platform {
            return None;
        }
        let (c, x, h) = bounding_box(&ring(&a.shape.outer));
        let (along, out) = ((c - center).dot(axis), (c - center).dot(across));
        let gap = out.abs() - half.y - h.y;
        if x.dot(axis).abs() < 0.998 || !(-1.5..6.0).contains(&gap) {
            return None;
        }
        let (lo, hi) = ((along - h.x).max(-half.x), (along + h.x).min(half.x));
        let between = |t: &Track| {
            let p = t.point.truncate() - center;
            let d = p.dot(across);
            // Farther along, a track that curves passes the line of the gap.
            p.dot(axis).abs() < 15.0 && d * out > 0.0 && d.abs() < out.abs()
        };
        if hi - lo < 8.0 || tracks.iter().any(between) {
            return None;
        }
        let p = |u: f32, v: f32| center + axis * u + across * v;
        let seam = (half.y + gap / 2.0).copysign(out);
        let (v0, v1) = (seam.min(0.0), seam.max(0.0));
        Some(Joint {
            floor: [p(lo, v0), p(hi, v0), p(hi, v1), p(lo, v1)],
            gap,
            center: c,
            half: h,
        })
    })
}

#[derive(Clone)]
struct Deck<'a> {
    shared: &'a shared::Deck,
    outline: &'a [Vec2],
    center: Vec2,
    axis: Vec2,
    half: Vec2,
    toward: Vec2,
    top: f32,
    /// Trains stop on both sides.
    both: bool,
    /// Ways in which trains leave, where the place of the ramp is known.
    ways: Vec<Way>,
    /// Name for signs, e.g., `Sheridan Station`.
    title: String,
    bounds: Vec<Bound>,
    signs: Signs,
}

/// Trains one way.
#[derive(Clone)]
struct Bound {
    /// Side of the platform: 1 toward the track, or -1.
    side: f32,
    way: Vec2,
    north: bool,
    calls: Vec<Call>,
}

/// Design of the signs under the canopies.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Signs {
    /// Lines, destinations, and the name on one long panel.
    Lines,
    /// The name alone, also between posts: the W Line.
    Names,
    /// The name beside a panel with an arrow and the destination.
    Bounds,
}

fn signs_of(calls: &[Call], commuter: bool, roof: Roof) -> Signs {
    let only = |r: &str| calls.iter().all(|c| c.route == r);
    let newer = roof == Roof::Other;
    if commuter || only("R") && newer {
        Signs::Bounds
    } else if only("W") {
        Signs::Names
    } else {
        Signs::Lines
    }
}

/// Roof of a downtown shelter.
#[derive(Clone, Copy)]
struct Vaults {
    /// Half the length along the platform.
    half: f32,
    /// A taller vault crosses the middle.
    cross: bool,
}

/// Trains one way at a platform.
#[derive(Clone, Copy)]
struct Way {
    /// End of the platform where the front door stops: 1 or -1 along the axis.
    end: f32,
    /// Side of the platform: 1 toward the track, or -1.
    side: f32,
    /// Meters from the middle to the edge on that side.
    edge: f32,
    /// The same at the landing's end, and the way of the edge beside the ramp,
    /// since platforms bend.
    seat: (f32, Vec2),
    north: bool,
    /// Where the front of a train stops, from the center toward the end.
    mark: f32,
    /// Shelters, by the meters from the mark back to their middle.
    roofs: [Option<(f32, Vaults)>; 2],
    ramp: Approach,
}

/// Where the ramp to a front door stands, in meters.
#[derive(Clone, Copy)]
struct Approach {
    /// The ramp leads ahead of the train, not back along the train.
    ahead: bool,
    /// From the front of the train back to the end of the landing which lies
    /// away from the ramp.
    from: f32,
    landing: f32,
    ramp: f32,
    /// The ramp turns back at a round end.
    fold: bool,
    /// A roof covers the landing.
    roof: bool,
}

impl Approach {
    /// From the front of the train to both ends, positive ahead.
    fn span(&self) -> [f32; 2] {
        let long = self.landing + self.ramp;
        if self.ahead {
            [-self.from, long - self.from]
        } else {
            [-self.from - long, -self.from]
        }
    }

    fn width(&self) -> f32 {
        if self.fold {
            2.0 * LANE
        } else {
            HighBlock::WIDTH
        }
    }
}

/// Both sides of a platform at a place `along` the axis, in meters `toward` the
/// track from the center.
fn sides(
    outline: &[Vec2],
    center: Vec2,
    [axis, toward]: [Vec2; 2],
    along: f32,
) -> Option<[f32; 2]> {
    let ends = outline.iter().zip(outline.iter().cycle().skip(1));
    let across = ends.filter_map(|(a, b)| {
        let [a, b] = [a, b].map(|p| {
            let p = *p - center;
            Vec2::new(p.dot(axis) - along, p.dot(toward))
        });
        (a.x * b.x < 0.0).then(|| a.y + (b.y - a.y) * a.x / (a.x - b.x))
    });
    across.fold(None, |found, v| {
        let [lo, hi] = found.unwrap_or([v, v]);
        Some([lo.min(v), hi.max(v)])
    })
}

impl Way {
    /// The way of trains which stop at a block of
    /// `assets/service/high_blocks.toml` on this platform.
    fn measured(
        s: &Stop,
        outline: &[Vec2],
        (center, axis, half): (Vec2, Vec2, Vec2),
        toward: Vec2,
        both: bool,
        edges: &[Edge],
    ) -> Option<Self> {
        s.block.as_ref()?;
        let travel = s.travel()?;
        let door = s.pos.truncate() - travel * 3.0;
        if !contains(outline, door) {
            return None;
        }
        // Trains keep right of a platform between the tracks.
        let side = if both && travel.perp().dot(toward) > 0.0 {
            -1.0
        } else {
            1.0
        };
        let along = |p: Vec2| (p - center).dot(axis);
        let edge_at = |place: f32| {
            edges.iter().find_map(|e| {
                let (a, b) = (along(e.a), along(e.b));
                let t = (place - a) / (b - a);
                let out = (e.a.lerp(e.b, t) - center).dot(toward) * side;
                ((0.0..=1.0).contains(&t) && out > 0.0).then_some(out)
            })
        };
        let edge = edge_at(along(door)).unwrap_or(half.y);
        let mut way = Self::new(s, (center, axis), side, edge)?;
        let near = way.end * (way.mark - way.ramp.from);
        let away = if way.ramp.ahead { way.end } else { -way.end };
        let far = near + away * (way.ramp.landing + way.ramp.ramp);
        let side_at = |place: f32| {
            let [lo, hi] = sides(outline, center, [axis, toward], place)?;
            Some(if side > 0.0 { hi } else { -lo })
        };
        if let (Some(a), Some(b)) = (side_at(near), side_at(far)) {
            let run = axis * (far - near) + toward * side * (b - a);
            way.seat = (a, run.normalize_or(axis) * (far - near).signum());
        }
        Some(way)
    }

    /// The way of trains at the other half of this platform, across the `seam`.
    fn beyond(s: &Stop, d: &Deck, seam: f32) -> Option<Self> {
        let door = s.pos.truncate() - s.travel()? * 3.0;
        let out = (door - d.center).dot(d.toward) * seam.signum();
        (!contains(d.outline, door) && (0.0..12.0).contains(&out))
            .then(|| Self::new(s, (d.center, d.axis), seam.signum(), 0.0))?
    }

    fn new(s: &Stop, (center, axis): (Vec2, Vec2), side: f32, edge: f32) -> Option<Self> {
        /// Length of the landing, and how far the front stops past it.
        const LANDING: f32 = 3.2;
        const PAST: f32 = 0.5;
        let block = s.block.as_ref()?;
        let travel = s.travel()?;
        let end = travel.dot(axis).signum();
        let mark = (s.pos.truncate() - center).dot(axis) * end;
        let ramp = Approach {
            ahead: !block.behind,
            from: if block.behind { PAST } else { LANDING + PAST },
            landing: LANDING,
            ramp: block.ramp,
            fold: block.turns,
            roof: block.roof,
        };
        Some(Self {
            end,
            side,
            edge,
            seat: (edge, axis),
            north: travel.y > 0.0,
            mark,
            roofs: [None; 2],
            ramp,
        })
    }

    fn all(
        stops: &[&Stop],
        (center, half): (Vec2, Vec2),
        axis: Vec2,
        toward: Vec2,
        both: bool,
    ) -> Vec<Self> {
        let folded = |ramp| Approach {
            ahead: true,
            from: 4.0,
            landing: 2.9,
            ramp,
            fold: true,
            roof: false,
        };
        let straight = |ahead| Approach {
            ahead,
            from: if ahead { 4.6 } else { 1.4 },
            landing: 3.2,
            ramp: 8.0,
            fold: false,
            roof: false,
        };
        let mut out: Vec<Self> = Vec::new();
        for s in stops {
            let Some(travel) = s.travel() else {
                continue;
            };
            let on = |n: &str| s.name.contains(n);
            // The ramps and shelters stand on the platform between the tracks.
            if on("20th") && !both {
                continue;
            }
            let north = s.desc.contains("North") || s.desc.contains("East");
            let end = travel.dot(axis).signum();
            // Trains keep right of a platform between the tracks.
            let side = if both && travel.perp().dot(toward) > 0.0 {
                -1.0
            } else {
                1.0
            };
            // Measured in aerial photos of 2022.
            let shelter = |half, cross| Some((half, Vaults { half, cross }));
            let roofs = if on("Auraria") {
                let main = Vaults {
                    half: 7.85,
                    cross: true,
                };
                let behind = if north { 22.0 } else { 60.0 };
                [Some((behind, main)), shelter(2.6, false)]
            } else if on("25th") {
                [shelter(6.25, false), None]
            } else if on("27th") || on("Downing") {
                [None; 2]
            } else {
                [shelter(7.85, true), None]
            };
            let way = Self {
                end,
                side,
                north,
                mark: (s.pos.truncate() - center).dot(axis) * end,
                edge: half.y,
                seat: (half.y, axis),
                roofs,
                ramp: if on("16th") || on("18th") || on("Downing") {
                    folded(6.3)
                } else if on("Auraria") && north {
                    folded(8.1)
                } else {
                    let ahead = !(on("27th") && north || on("Auraria"));
                    straight(ahead)
                },
            };
            // A platform may be cut in two between tiles.
            let here = |w: &Self| (-half.x..half.x + 5.0).contains(&(w.mark - 3.0));
            if here(&way) && out.iter().all(|w| w.end != end) {
                out.push(way);
            }
            // Trains leave the terminal the way they came.
            if on("Downing") {
                out.push(Self {
                    end: -end,
                    north: false,
                    mark: half.x - 1.0,
                    roofs: [shelter(6.25, false), None],
                    ramp: straight(true),
                    ..way
                });
            }
        }
        out
    }
}

impl Deck<'_> {
    /// Calls and the way of the trains in front of someone who reads a sign
    /// which faces `n`, or of all trains.
    fn bound<'b>(&'b self, n: Vec3, all: &'b [Call]) -> (&'b [Call], Vec2) {
        let side = n.truncate().dot(self.toward).signum();
        let bounds = &self.bounds;
        let bound = bounds.iter().find(|b| b.side == side).or(bounds.first());
        bound.map_or((all, self.axis), |b| (&b.calls[..], b.way))
    }

    /// Moves a place `along` the platform out of a ramp in the way: past the
    /// ramp, or back beside the train.
    fn clear(&self, along: f32, past: bool) -> f32 {
        // Roofs reach past the landing.
        let margin = |w: &Way| if w.ramp.roof { 2.6 } else { 0.4 };
        // Lamp posts are slim, and timetables reach across the platform.
        let reach = if past {
            self.spine() + 0.4
        } else {
            self.spine() * BOARD + 0.85
        };
        let within = |w: &&Way| {
            let [back, front] = w.ramp.span();
            let margin = margin(w);
            let narrow = w.edge - w.ramp.width() < reach;
            (w.ramp.fold || narrow)
                && (back - margin..front + margin).contains(&(along * w.end - w.mark))
        };
        let way = self.ways.iter().find(within);
        way.map_or(along, |w| {
            let [back, front] = w.ramp.span();
            let to = if past {
                front + 2.0 + margin(w)
            } else {
                back - 13.0
            };
            w.end * (w.mark + to)
        })
    }

    /// World point `along` the axis from the center and `out` toward the track.
    fn at(&self, along: f32, out: f32) -> Vec3 {
        (self.center + self.axis * along + self.toward * out).extend(self.top)
    }

    /// Meters toward the track to the seam with the other half, given the
    /// [`joint`].
    fn seam(&self, joint: &Joint) -> f32 {
        let out = |p: Vec2| (p - self.center).dot(self.toward);
        let [a, b] = [out(joint.floor[0]), out(joint.floor[2])];
        if a.abs() > b.abs() { a } else { b }
    }

    /// Meters toward the track to the middle of the island of which this is a
    /// half, and half of the island's width.  `None` when the halves lie apart.
    fn island(&self, joint: &Joint) -> Option<(f32, f32)> {
        let out = (joint.center - self.center).dot(self.toward);
        let far = out.abs() + joint.half.y;
        (joint.gap < 0.5).then_some((
            out.signum() * (far - self.half.y) / 2.0,
            (far + self.half.y) / 2.0,
        ))
    }

    fn holds(&self, p: Vec3) -> bool {
        contains(self.outline, p.truncate())
    }

    /// From the axis to the middle of the platform, which may bend.
    fn bend(&self, along: f32) -> f32 {
        let sides = sides(self.outline, self.center, [self.axis, self.toward], along);
        sides.map_or(0.0, |[lo, hi]| (lo + hi) / 2.0)
    }

    /// Moves a roof across the platform, and narrows the roof where needed, so
    /// that the roof ends beside the trains.  `out` is the middle of the roof,
    /// from the platform's axis at `along`.
    fn beside_trains(
        &self,
        s: &Site,
        along: f32,
        toward: Vec2,
        out: f32,
        half: Vec2,
    ) -> (f32, f32) {
        /// Farthest move away from a track, over the walk behind.
        const BACK: f32 = 1.2;
        let mut room = [out - half.y - BACK, out + half.y + BACK];
        let middle = self.at(along, 0.0);
        for u in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let p = middle + (toward.perp() * u * half.x).extend(0.0);
            let beside = (p.truncate() - self.center).dot(self.axis);
            let spot = (self.at(beside, self.bend(beside)) - p).truncate();
            for (x, train) in trains(s, p, toward) {
                if x > spot.dot(toward) {
                    room[1] = room[1].min(x - train - 0.12);
                } else {
                    room[0] = room[0].max(x + train + 0.12);
                }
            }
        }
        let [lo, hi] = room;
        let wide = half.y.min((hi - lo) / 2.0).max(0.5);
        (out.min(hi - wide).max(lo + wide), wide)
    }

    /// Whether a ramp takes the `side` of the platform there.
    fn ramp(&self, along: f32, side: f32) -> bool {
        self.ways.iter().any(|w| {
            let [back, front] = w.ramp.span();
            w.side == side && (back - 1.0..front + 1.0).contains(&(along * w.end - w.mark))
        })
    }

    /// Distance from the track side where canopy posts and benches line up.
    fn spine(&self) -> f32 {
        if self.both {
            0.0
        } else {
            -(self.half.y - 1.1).max(0.0)
        }
    }
}

/// Edges that a train stops beside, split where the outline bends.
/// Platform for buses, a curb above the ground.
fn curbside(s: &mut Site, outline: &[Vec2], near: f32) {
    let shift = s.origin.truncate().as_vec2();
    let local: Vec<Vec2> = outline.iter().map(|p| *p - shift).collect();
    let mut b = Builder::new();
    b.slab(concrete(outline[0]), &polygon(&local), -0.4, 0.15);
    b.drape(|p| s.ground(p + shift, near) - s.origin.z as f32);
    for out in [&mut s.near, &mut s.far] {
        out.merge(&b, glam::Affine3A::IDENTITY);
    }
}

fn serves_buses(s: &Site, outline: &[Vec2]) -> bool {
    s.input.tile.props.iter().any(|p| {
        let q = Vec2::new(p.pos[0], p.pos[1]);
        matches!(p.kind, PropKind::BusStopSign { .. })
            && (contains(outline, q) || edge_distance(outline, q) < 4.0)
    })
}

fn boarding(streets: &Streets, outline: &[Vec2]) -> Vec<Edge> {
    let mut out = Vec::new();
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let d = (b - a).normalize_or_zero();
        if a.distance(b) < 2.0 {
            continue;
        }
        let beside = streets.tracks((a + b) / 2.0, 3.6).iter().any(|t: &Track| {
            t.dir.dot(d).abs() > 0.94 && (t.point.truncate() - (a + b) / 2.0).dot(d.perp()) < 0.0
        });
        if beside {
            out.push(Edge { a, b });
        }
    }
    out
}

/// Railing along the edges without a train.
fn guard(s: &mut Site, d: &Deck, boarding: &[Edge], joint: Option<&Joint>, color: Color) {
    let pal = &s.lib.palette;
    let n = d.outline.len();
    for i in 0..n {
        let (a, b) = (d.outline[i], d.outline[(i + 1) % n]);
        let len = a.distance(b);
        if len < 6.0 || boarding.iter().any(|e| e.a == a) {
            continue;
        }
        let dir = (b - a) / len;
        // Riders walk in at the ends and wherever the ground is level.
        let mid = (a + b) / 2.0 - dir.perp() * 1.0;
        if joint.is_some_and(|j| contains(&j.floor, (a + b) / 2.0)) {
            continue;
        }
        let top = d.shared.height(mid.as_dvec2()) as f32;
        let drop = top - s.ground(mid, top);
        if drop < 0.45 || dir.dot(d.axis).abs() < 0.8 {
            continue;
        }
        let inset = dir.perp() * 0.12;
        let p = s.local((a + inset).extend(d.top));
        let q = s.local((b + inset).extend(d.top));
        railing(&mut s.near, &mut s.far, pal, color, p, q);
    }
}

/// Picket railing, 1.07 m tall.
pub(super) fn railing(
    near: &mut Builder,
    far: &mut Builder,
    pal: &Palette,
    color: Color,
    a: Vec3,
    b: Vec3,
) {
    bent_railing(near, far, pal, color, &[a, b]);
}

fn bent_railing(near: &mut Builder, far: &mut Builder, pal: &Palette, color: Color, path: &[Vec3]) {
    let skin = pal.painted(color);
    let up = Vec3::Z;
    let len: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let gap = len / (len / 1.8).ceil().max(1.0);
    let mut post = |p: Vec3| {
        near.tube(skin, p, p + up * 1.07, 0.025, 0.025, 6, false);
        far.tube(skin, p, p + up * 1.07, 0.025, 0.025, 3, false);
    };
    // Meters from the path's start to the next post.
    let (mut next, mut done) = (0.0, 0.0);
    for w in path.windows(2) {
        let step = w[0].distance(w[1]);
        while next < done + step - 0.01 {
            post(w[0].lerp(w[1], (next - done) / step));
            next += gap;
        }
        done += step;
    }
    path.last().copied().into_iter().for_each(&mut post);
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        for z in [0.12, 0.95, 1.07] {
            near.tube(skin, a + up * z, b + up * z, 0.019, 0.019, 5, false);
        }
        for z in [0.12, 1.07] {
            far.tube(skin, a + up * z, b + up * z, 0.02, 0.02, 3, false);
        }
        pal.pickets(near, color, [a + up * 0.12, b + up * 0.12], 0.83, 0.13);
    }
}

const MODULE: f32 = 9.0;
/// Where timetables stand, as a share of the way from the middle to the spine.
const BOARD: f32 = 0.6;

fn canopies(s: &mut Site, d: &Deck, style: Style, name: &str, calls: &[Call]) {
    if let Roof::Flat(color) = style.roof {
        slab(s, d, style.frame, color, calls);
        return;
    }
    if style.roof == Roof::Grid {
        grid(s, d, calls);
        return;
    }
    let spine = d.spine();
    let downtown = |w: &Way| {
        let w = *w;
        let place = move |(behind, v)| (w.end * (w.mark - behind), w, v);
        w.roofs.into_iter().flatten().map(place)
    };
    let places: Vec<(f32, Way, Vaults)> = d.ways.iter().flat_map(downtown).collect();
    for (along, w, v) in places {
        let mid = d.at(along, spine);
        if !d.holds(d.at(along, 0.0)) || !d.holds(mid) {
            continue;
        }
        let heading = d.toward.y.atan2(d.toward.x);
        // The signs stand out past both edges.
        const SIGNS: f32 = 0.36;
        let [front, back] = reach(d.both);
        let half = (front + back) / 2.0 + SIGNS;
        let middle = spine + (front - back) / 2.0;
        let (middle, half) = d.beside_trains(s, along, d.toward, middle, Vec2::new(v.half, half));
        let front = if d.both {
            half - SIGNS
        } else {
            2.0 * (half - SIGNS) - back
        };
        let back = if d.both { front } else { back };
        let mid = d.at(along, middle - (front - back) / 2.0);
        let f = Frame::facing(s.local(mid), heading);
        let pal = &s.lib.palette;
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            crossed(b, pal, &f, [front, back], v, name, fine);
            let middle = f.moved(0.0, 0.0, (front - back) / 2.0);
            let wide = (front + back - 0.6).min(3.2);
            direction(b, pal, &middle, v.half, wide, [w.north; 2]);
        }
        if v.half < 4.0 {
            continue;
        }
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            under(b, pal, &f, d, style, calls, fine);
        }
        seats(s, &f, heading, d.both, calls);
        // Behind the shelter's posts, away from the ramp.
        let rear = -w.end * f.r.truncate().dot(d.axis).signum();
        let can = f.at(4.6 * rear, 0.0, 0.2) + s.origin.as_vec3();
        s.add(Item::TrashCan, can, heading);
    }
}

/// The next trains, and benches between the posts, under a canopy.
fn seats(s: &mut Site, f: &Frame, heading: f32, both: bool, calls: &[Call]) {
    let screen = f.moved(-3.2, 2.75, 0.8).turned(PI / 2.0);
    led(&mut s.near, &s.lib.palette, &screen, calls);
    for k in [-2.6f32, 2.6] {
        let p = f.at(k, 0.0, if both { 0.55 } else { 0.35 });
        s.add(Item::Bench, p + s.origin.as_vec3(), heading);
        if both {
            let q = f.at(k, 0.0, -0.55) + s.origin.as_vec3();
            s.add(Item::Bench, q, heading + PI);
        }
    }
}

/// Part of the platform below a canopy.
#[derive(Clone, Copy)]
struct Shade {
    /// Middle on the platform, along the axis and toward the track.
    middle: Vec2,
    half: Vec2,
}

impl Shade {
    fn covers(&self, along: f32, out: f32) -> bool {
        let d = (Vec2::new(along, out) - self.middle).abs();
        d.x < self.half.x + 0.4 && d.y < self.half.y + 0.4
    }
}

/// Meters from `p` along `toward` to each track beside a platform, and from the
/// middle of the track to the side of a train.
fn trains(s: &Site, p: Vec3, toward: Vec2) -> Vec<(f32, f32)> {
    let tracks = s.streets.tracks(p.truncate(), 12.0).into_iter();
    tracks
        .filter(|t| (t.point.z - p.z).abs() < 3.0)
        .map(|t| {
            let half = match t.kind {
                RailKind::LightRail => 1.33,
                _ => 1.6,
            };
            ((t.point - p).truncate().dot(toward), half)
        })
        .collect()
}

/// A canopy measured in aerial photos.
struct Large {
    cover: landing_roof::Cover,
    shade: Shade,
    /// Side of the platform with the track: 1 toward the track, or -1.
    side: f32,
    /// The deck's way toward the track, where the canopy stands.
    toward: Vec2,
    north: bool,
    /// Trains stop on both sides.
    island: bool,
    /// A vault which turns across the platform.
    across: bool,
}

impl Large {
    /// Follows the track where the platform bends, and keeps clear of trains.
    fn beside_track(mut self, s: &Site, d: &Deck, gap: Option<f32>) -> Self {
        let Vec2 {
            x: along,
            y: mut out,
        } = self.shade.middle;
        let p = d.at(along, 0.0);
        let bend = d.bend(along);
        let beside = |x: f32| (x - bend) * self.side;
        let near = |t: &&Track| {
            (t.point.z - p.z).abs() < 3.0 && beside((t.point - p).truncate().dot(d.toward)) > 0.0
        };
        let tracks = s.streets.tracks(d.at(along, bend).truncate(), 12.0);
        let toward = tracks.iter().find(near).map_or(d.toward, |t| {
            let across = t.dir.perp();
            across * across.dot(d.toward).signum()
        });
        let edge = trains(s, p, toward)
            .into_iter()
            .filter(|(x, _)| beside(*x) > 0.0)
            .min_by(|a, b| beside(a.0).total_cmp(&beside(b.0)));
        if let (Some(gap), Some((x, train))) = (gap, edge) {
            out = x - self.side * (train + 0.07 + gap + self.shade.half.y);
        }
        self.toward = toward;
        let (out, wide) = d.beside_trains(s, along, self.toward, out, self.shade.half);
        if wide < self.shade.half.y && !self.across {
            self.cover = self.cover.widened(2.0 * wide);
            self.shade.half.y = wide;
        }
        self.shade.middle.y = out;
        self
    }

    fn new(w: &Way, c: Canopy, name: &str, spine: f32, toward: Vec2) -> Self {
        let [from, to] = c.along;
        let long = to - from;
        let mut cover = landing_roof::large(name, c.across.unwrap_or(long));
        if let Some(wide) = c.wide {
            cover = cover.widened(wide);
        }
        let mut wide = cover.width();
        if let Some(reach) = c.across {
            cover = cover.widened(long).raised(0.45);
            wide = reach;
        }
        let landing = if w.ramp.ahead {
            w.ramp.from - w.ramp.landing
        } else {
            w.ramp.from
        };
        let above = from < landing + w.ramp.landing && to > landing;
        cover.rear = above && c.out.is_some_and(|out| out > -1.0);
        let out = (c.out).map_or(spine, |out| w.side * (w.edge - out - wide / 2.0));
        Self {
            cover,
            shade: Shade {
                middle: Vec2::new(w.end * (w.mark - (from + to) / 2.0), out),
                half: Vec2::new(long, wide) / 2.0,
            },
            side: w.side,
            toward,
            north: w.north,
            island: c.out.is_none(),
            across: c.across.is_some(),
        }
    }
}

/// Draws a canopy of the commuter rail list, with the middle at `p`.
fn commuter_canopy(
    s: &mut Site,
    d: &Deck,
    c: &commuter::Canopy,
    p: Vec2,
    name: &str,
    calls: &[Call],
) -> Shade {
    let off = p - d.center;
    let shade = Shade {
        middle: Vec2::new(off.dot(d.axis), off.dot(d.toward)),
        half: c.half(),
    };
    s.roofs.push(Footprint {
        middle: p,
        along: d.axis,
        half: c.half(),
    });
    let heading = d.toward.y.atan2(d.toward.x);
    let f = Frame::facing(s.local(p.extend(d.top)), heading);
    let line = f.moved(0.0, 0.0, c.post);
    let style = Style {
        frame: rgb(c.screen()),
        roof: Roof::Other,
    };
    let pal = &s.lib.palette;
    for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
        c.draw(b, pal, &f, fine);
        if c.shelters() {
            for bay in c.bays() {
                screens(b, pal, &line, style, bay, false, art(name));
            }
        }
    }
    if !c.shelters() {
        return shade;
    }
    for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
        under(b, pal, &line, d, style, calls, fine);
    }
    seats(s, &line, heading, d.both, calls);
    let lamp = c.lamp();
    let at = f.at(0.0, lamp.y, lamp.x).as_dvec3() + s.origin;
    s.light(Light::spot(
        at,
        Vec3::NEG_Z,
        kelvin(4000.0),
        320.0,
        12.0,
        1.0,
        1.5,
    ));
    let can = line.at(c.half().x - 0.6, 0.0, 0.2) + s.origin.as_vec3();
    s.add(Item::TrashCan, can, heading);
    shade
}

fn large_canopy(s: &mut Site, d: &Deck, c: &Large, style: Style, name: &str, calls: &[Call]) {
    /// Longest canopy with one group of seats.
    const GROUP: f32 = 25.0;
    let toward = c.toward * c.side;
    let heading = toward.y.atan2(toward.x);
    let Vec2 { x: along, y: out } = c.shade.middle;
    let middle = d.at(along, 0.0) + (c.toward * out).extend(0.0);
    let f = Frame::facing(s.local(middle), heading);
    let pal = &s.lib.palette;
    let over = if c.across { f.turned(PI / 2.0) } else { f };
    let line = f.moved(0.0, 0.0, c.cover.posts());
    let long = 2.0 * c.shade.half.x;
    let groups = (long / GROUP).ceil().max(1.0);
    let groups: Vec<Frame> = (0..groups as i32)
        .map(|i| line.moved(long * ((i as f32 + 0.5) / groups - 0.5), 0.0, 0.0))
        .collect();
    for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
        landing_roof::canopy(b, pal, &over, &c.cover, fine);
        crests(b, pal, &over, c, name, fine);
        for g in groups.iter().filter(|_| !c.across) {
            screens(b, pal, g, style, [-3.4, 3.4], c.island, art(name));
        }
    }
    if c.across {
        return;
    }
    for g in &groups {
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            under(b, &s.lib.palette, g, d, style, calls, fine);
        }
        seats(s, g, heading, c.island, calls);
        let can = g.at(4.6, 0.0, 0.2) + s.origin.as_vec3();
        s.add(Item::TrashCan, can, heading);
    }
}

/// Name signs at both ends of a large canopy, on a frame at the middle.
fn crests(b: &mut Builder, p: &Palette, f: &Frame, c: &Large, name: &str, fine: bool) {
    use landing_roof::Crest;
    let long = c.shade.half.x;
    let half = c.cover.width() / 2.0;
    let (arc, inset, text) = match c.cover.crest {
        Crest::None => return,
        Crest::Board => {
            canopies::englewood(b, p, f, long, c.cover.eave, fine);
            return;
        }
        Crest::Vault => {
            let arc = Arc {
                half,
                foot: c.cover.eave,
                rise: 0.6,
            };
            // Each end of an island tells the direction which leads out there.
            let north = [1.0f32, -1.0].map(|e| if c.island { f.r.y * e > 0.0 } else { c.north });
            direction(b, p, &f.moved(0.0, 0.7, 0.0), long, 3.2, north);
            (arc, -0.05, format!("{name} Station"))
        }
        Crest::Ridge => {
            let arc = Arc {
                half: 1.5,
                foot: c.cover.eave + 0.55,
                rise: 0.45,
            };
            (arc, 0.6, name.to_owned())
        }
    };
    for e in [1.0f32, -1.0] {
        let g = Frame {
            o: f.at((long - inset) * e, 0.0, 0.0),
            r: -f.n * e,
            up: f.up,
            n: f.r * e,
        };
        named_arch(b, p, &g, arc, &text, if fine { 14 } else { 6 });
    }
}

/// Signs under one canopy, which read from the edges of the platform.
fn under(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    d: &Deck,
    style: Style,
    calls: &[Call],
    fine: bool,
) {
    let faces = [f.n, -f.n].map(|n| d.bound(n, calls));
    match d.signs {
        Signs::Names => {
            let g = f.moved(0.0, 2.36, 0.0);
            signs::name(b, p, &g, &d.title, [3.0, 0.48], fine);
            signs::rods(b, p, &g.moved(0.0, 0.48, 0.0), [-1.2, 1.2], 0.6);
        }
        Signs::Bounds => {
            const SIZE: [f32; 2] = [2.7, 0.46];
            let g = f.moved(0.0, 2.32, 0.0);
            signs::name(b, p, &g.moved(-1.7, 0.0, 0.0), &d.title, SIZE, fine);
            signs::bound(b, p, &g.moved(1.7, 0.0, 0.0), faces, SIZE, fine);
            for u in [-1.7, 1.7] {
                let g = g.moved(u, SIZE[1], 0.0);
                signs::rods(b, p, &g, [-1.1, 1.1], 0.2);
            }
        }
        Signs::Lines => {
            let v = if style.roof == Roof::Crossed {
                2.2
            } else {
                2.4
            };
            // Posts stand in the middle of these roofs.
            let out: &[f32] = match (d.both, style.roof) {
                (true, Roof::Hung) => &[-0.6, 0.6],
                (true, _) => &[0.0],
                (false, _) => &[0.9],
            };
            for out in out {
                let g = f.moved(0.0, v, *out);
                signs::lines(b, p, &g, &d.title, faces.map(|x| x.0), fine);
                let top = g.moved(0.0, signs::LINES[1], 0.0);
                signs::rods(b, p, &top, [-1.4, 1.4], 0.4);
            }
        }
    }
}

/// The airport's roof: one flat slab over the end of the platform beside the
/// station's hall, with closets at both ends.  The map splits the platform
/// into halves, and one of them draws the roof.
fn slab(s: &mut Site, d: &Deck, frame: Color, color: Color, calls: &[Call]) {
    const CENTER: Vec2 = Vec2::new(27901.2, 10505.0);
    const LONG: f32 = 18.0;
    const WIDE: f32 = 6.2;
    const BAYS: i32 = 4;
    if !d.both && d.center.x > CENTER.x {
        return;
    }
    let f = Frame::facing(s.local(CENTER.extend(d.top)), 0.0);
    let pal = &s.lib.palette;
    let (metal, post) = (pal.painted(color), pal.painted(frame));
    let h = 4.0;
    for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
        b.bar(
            metal,
            &f,
            -LONG,
            LONG,
            h + 0.45,
            h + 0.7,
            -WIDE,
            WIDE,
            skip::BOTTOM,
        );
        // The underside rises from the posts to thin edges.
        for g in [f, f.flipped()] {
            b.quad(
                metal,
                [
                    g.at(-LONG, h + 0.45, WIDE),
                    g.at(-LONG, h, 1.2),
                    g.at(LONG, h, 1.2),
                    g.at(LONG, h + 0.45, WIDE),
                ],
            );
            let e = g.turned(PI / 2.0);
            b.quad(
                metal,
                [
                    e.at(-WIDE, h + 0.45, LONG),
                    e.at(-1.2, h, LONG),
                    e.at(1.2, h, LONG),
                    e.at(WIDE, h + 0.45, LONG),
                ],
            );
        }
        let s = crate::facades::shelf_down(&f, 0.0, h);
        b.rect(metal, &s, -LONG, LONG, -1.2, 1.2, 0.0);
        for i in 0..=BAYS {
            let u = (i as f32 / BAYS as f32 * 2.0 - 1.0) * (LONG - 1.6);
            for k in [-0.9f32, 0.9] {
                b.bar(
                    post,
                    &f,
                    u - 0.14,
                    u + 0.14,
                    0.0,
                    h,
                    k - 0.14,
                    k + 0.14,
                    skip::CAPS,
                );
            }
            if fine && i < BAYS {
                for k in [-0.45f32, 0.45] {
                    let g = u + LONG / BAYS as f32;
                    b.rect(
                        pal.lamp(Lamp::Ceiling),
                        &s,
                        g - 0.75,
                        g + 0.75,
                        k - 0.06,
                        k + 0.06,
                        0.02,
                    );
                }
            }
        }
        for u in [-LONG - 4.6, LONG + 1.6] {
            b.bar(
                metal.shaded(0.72),
                &f,
                u,
                u + 3.0,
                0.0,
                3.1,
                -1.5,
                1.5,
                skip::BOTTOM,
            );
            if fine {
                for g in [f, f.flipped()] {
                    for k in 1..4 {
                        let x = if g.r.dot(f.r) > 0.0 { u } else { -u - 3.0 };
                        let x = x + k as f32 * 0.75;
                        b.rect(post, &g, x - 0.012, x + 0.012, 0.1, 2.5, 1.505);
                    }
                }
            }
        }
    }
    for u in [-12.0f32, 0.0, 12.0] {
        let g = f.moved(u, 2.75, 0.0).turned(PI / 2.0);
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            signs::name(b, &s.lib.palette, &g, &d.title, [3.0, 0.48], fine);
            let top = g.moved(0.0, 0.48, 0.0);
            signs::rods(b, &s.lib.palette, &top, [-1.2, 1.2], 0.8);
        }
        let screen = f.moved(u - 3.0, 2.75, 0.0).turned(PI / 2.0);
        led(&mut s.near, &s.lib.palette, &screen, calls);
        for k in [0.0f32, 0.7] {
            let p = f.at(u + 3.0 + k, 0.0, 0.0) + s.origin.as_vec3();
            s.add(Item::TrashCan, p, 0.0);
        }
    }
}

fn light_rail(calls: &[Call]) -> bool {
    let line = |c: &Call| matches!(c.route.as_str(), "C" | "E" | "W" | "L" | "D");
    calls.iter().any(line)
}

/// Count of the bays below the roof of a strip.
fn bays(d: &Deck, light_rail: bool) -> i32 {
    let margin = if light_rail { 8.0 } else { 14.0 };
    ((d.half.x - margin) * 2.0 / MODULE).floor() as i32
}

/// The middle of the bay closest to `along` which has neither a windscreen nor
/// a ramp.
fn open_bay(d: &Deck, along: f32) -> f32 {
    let count = bays(d, true);
    // The roof's frame may face either way along the axis.
    let way = d.toward.perp().dot(d.axis).signum();
    let middle = |i: i32| way * (i as f32 + 0.5 - count as f32 / 2.0) * MODULE;
    let free = (1..count).step_by(2).map(middle);
    free.filter(|&a| d.clear(a, false) == a)
        .min_by(|a, b| (a - along).abs().total_cmp(&(b - along).abs()))
        .unwrap_or(along)
}

/// White canopy that runs the whole platform and ends in rings.
/// Returns half the size of the roof.
fn strip(s: &mut Site, d: &Deck, calls: &[Call]) -> Option<Vec2> {
    let light_rail = light_rail(calls);
    let heading = d.toward.y.atan2(d.toward.x);
    let count = bays(d, light_rail);
    if count < 2 {
        return None;
    }
    let len = count as f32 * MODULE;
    let f = Frame::facing(s.local(d.at(0.0, 0.0)), heading);
    let (h, wide) = (3.7, d.half.y.clamp(1.3, 2.1));
    let pal = &s.lib.palette;
    for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
        if light_rail {
            flat_roof(b, pal, &f, count, h, wide, fine);
        } else {
            ribbed_roof(b, pal, &f, count, h, (d.half.y - 1.0).clamp(1.3, 3.8), fine);
        }
    }
    for i in (0..count).step_by(2) {
        let u = -len / 2.0 + (i as f32 + 0.5) * MODULE;
        let g = f.moved(u, 2.75, 0.0);
        let faces = [f.n, -f.n].map(|n| d.bound(n, calls));
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            let p = &s.lib.palette;
            if light_rail {
                signs::terminal(b, p, &g, fine);
            } else {
                signs::bound(b, p, &g, faces, [3.4, 0.55], fine);
            }
            signs::rods(b, p, &g.moved(0.0, 0.5, 0.0), [-1.5, 1.5], 0.6);
        }
        if light_rail {
            for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
                windscreen(b, &s.lib.palette, &f.moved(u, 0.0, 0.0), fine);
            }
            if i % 4 == 0 {
                let g = f.moved(u - MODULE, 2.75, 0.0).turned(PI / 2.0);
                track_sign(&mut s.near, &s.lib.palette, &g, d.toward);
            }
        }
        for (k, turn) in [(0.35f32, 0.0), (-0.35, PI)] {
            let p = f.at(u + 2.2, 0.0, k) + s.origin.as_vec3();
            let along = (p.truncate() - d.center).dot(d.axis);
            if (d.both || turn == 0.0) && !d.ramp(along, k.signum()) {
                s.add(Item::Bench, p, heading + turn);
            }
        }
        let can = f.at(u - 2.4, 0.0, 0.0) + s.origin.as_vec3();
        s.add(Item::TrashCan, can, heading);
    }
    for i in 0..count {
        let u = -len / 2.0 + (i as f32 + 0.5) * MODULE;
        let at = f.at(u, h - 0.1, 0.0).as_dvec3() + s.origin;
        let color = kelvin(4000.0);
        s.light(Light::spot(at, Vec3::NEG_Z, color, 240.0, 10.0, 1.0, 1.5));
    }
    Some(Vec2::new(len / 2.0 + 2.6, wide))
}

/// Glass between two of the strip's posts.
fn windscreen(b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
    let white = p.painted(rgb(0xe9ebe9));
    let u = MODULE / 2.0 - 0.13;
    b.rect(p.clear, f, -u, u, 0.36, 2.2, 0.0);
    for v in [0.3, 2.2] {
        b.bar(white, f, -u, u, v, v + 0.07, -0.035, 0.035, skip::ENDS);
    }
    if fine {
        for i in 1..4 {
            let x = -u + 2.0 * u * i as f32 / 4.0;
            b.bar(
                white,
                f,
                x - 0.012,
                x + 0.012,
                0.36,
                2.2,
                -0.015,
                0.015,
                skip::CAPS,
            );
        }
    }
}

/// Black sign across the platform that names the track on each side.
fn track_sign(b: &mut Builder, p: &Palette, f: &Frame, toward: Vec2) {
    let (w, h) = (1.9, 0.26);
    b.bar(
        p.painted(BLACK),
        f,
        -w / 2.0,
        w / 2.0,
        0.0,
        h,
        -0.04,
        0.04,
        0,
    );
    for u in [-w * 0.4, w * 0.4] {
        let q = |v: f32| f.at(u, v, 0.0);
        b.tube(p.painted(BLACK), q(h), q(h + 0.75), 0.013, 0.013, 4, false);
    }
    for g in [*f, f.flipped()] {
        let g = g.moved(0.0, 0.0, 0.042);
        for side in [-1.0f32, 1.0] {
            // Track 11 runs southeast of the platform.
            let out = toward * (g.r.truncate().dot(toward) * side).signum();
            let name = if out.x > 0.0 { "TRACK 11" } else { "TRACK 12" };
            let t = Text::new(Font::Black, 0.1, WHITE).oblique();
            p.label_within(b, &g.moved(side * 0.42, 0.08, 0.0), name, &t, 0.6);
            let tip = g.moved(side * 0.83, 0.13, 0.002);
            signs::arrow(b, p.painted(WHITE), &tip, 0.13, -side * PI / 2.0);
        }
    }
}

/// Poles with a lamp on each side, along the platform without boarding.
fn crew_lamps(s: &mut Site, center: Vec2, axis: Vec2, half: f32, top: f32) {
    let f = Frame::facing(s.local(center.extend(top)), axis.y.atan2(axis.x));
    let white = s.lib.palette.painted(rgb(0xe9ebe9));
    let count = (half * 2.0 / 16.0).floor() as i32;
    for i in 0..count {
        let g = f.moved(0.0, 0.0, (i as f32 - (count - 1) as f32 / 2.0) * 16.0);
        for (b, sides) in [(&mut s.near, 10), (&mut s.far, 4)] {
            b.tube(
                white,
                g.at(0.0, 0.0, 0.0),
                g.at(0.0, 5.2, 0.0),
                0.07,
                0.06,
                sides,
                true,
            );
            b.bar(white, &g, -0.75, 0.75, 5.1, 5.18, -0.04, 0.04, 0);
            for k in [-0.55f32, 0.55] {
                b.bar(white, &g, k - 0.3, k + 0.3, 5.0, 5.2, -0.17, 0.17, 0);
                let lamp = s.lib.palette.lamp(Lamp::Ceiling);
                b.rect(lamp, &g.shelf(k, 4.99, 0.0), -0.24, 0.24, -0.12, 0.12, 0.0);
            }
        }
        let at = g.at(0.0, 4.9, 0.0).as_dvec3() + s.origin;
        s.light(Light::point(at, kelvin(4000.0), 420.0, 14.0));
    }
}

/// The hall's canopies: frosted glass hung under a spine and crescent ribs,
/// inside a pipe bent around the ends.
fn ribbed_roof(b: &mut Builder, p: &Palette, f: &Frame, count: i32, h: f32, wide: f32, fine: bool) {
    let white = p.painted(rgb(0xe9ebe9));
    let glass = Skin::new(p.frosted, WHITE);
    let e = count as f32 * MODULE / 2.0;
    let ring = wide.min(2.0);
    let sides = if fine { 14 } else { 5 };
    for i in 0..=count {
        let u = -e + i as f32 * MODULE;
        b.tube(
            white,
            f.at(u, 0.3, 0.0),
            f.at(u, h + 0.7, 0.0),
            0.2,
            0.2,
            sides,
            false,
        );
        b.tube(
            p.steel,
            f.at(u, 0.0, 0.0),
            f.at(u, 0.4, 0.0),
            0.23,
            0.23,
            sides,
            true,
        );
    }
    b.bar(white, f, -e, e + 0.2, h + 0.7, h + 0.95, -0.12, 0.12, 0);
    let steps = if fine { 6 } else { 2 };
    for i in 0..=count * 2 {
        let u = -e + i as f32 * MODULE / 2.0;
        // A crescent stands on each side of the spine.
        let edge = |k: i32| {
            let x = k as f32 / steps as f32;
            let bow = 1.0 - x * x;
            let v = ring * x;
            (v, h + 0.42 + 0.12 * bow, h + 0.56 + 0.38 * bow)
        };
        for side in [-1.0f32, 1.0] {
            for k in 0..steps {
                let ((v0, l0, t0), (v1, l1, t1)) = (edge(k), edge(k + 1));
                for (face, turn) in [(0.03f32, side), (-0.03, -side)] {
                    let q = [
                        f.at(u + face, l0, v0 * side),
                        f.at(u + face, l1, v1 * side),
                        f.at(u + face, t1, v1 * side),
                        f.at(u + face, t0, v0 * side),
                    ];
                    b.quad(
                        white,
                        if turn < 0.0 {
                            q
                        } else {
                            [q[1], q[0], q[3], q[2]]
                        },
                    );
                }
            }
            // The rail under the glass tapers toward the platform's edge.
            let q = [
                f.at(u, h - 0.22, 0.0),
                f.at(u, h + 0.08, wide * side),
                f.at(u, h + 0.16, wide * side),
                f.at(u, h + 0.16, 0.0),
            ];
            b.quad(white, q);
            b.quad(white, [q[1], q[0], q[3], q[2]]);
        }
    }
    for i in 0..count * 2 {
        let u = -e + i as f32 * MODULE / 2.0;
        let q = [
            f.at(u + 0.04, h + 0.18, wide),
            f.at(u + MODULE / 2.0 - 0.04, h + 0.18, wide),
            f.at(u + MODULE / 2.0 - 0.04, h + 0.18, -wide),
            f.at(u + 0.04, h + 0.18, -wide),
        ];
        b.quad(glass, q);
        let lamp = p.lamp(Lamp::Ceiling);
        let mid = u + MODULE / 4.0;
        b.rect(
            lamp,
            &f.shelf(mid, h + 0.1, 0.35),
            -0.6,
            0.6,
            -0.05,
            0.05,
            0.0,
        );
    }
    let n = if fine { 14 } else { 6 };
    let mut pipe: Vec<Vec3> = Vec::new();
    for k in [1.0f32, -1.0] {
        pipe.extend((0..=n).map(|i| {
            let a = PI * i as f32 / n as f32;
            f.at(k * (e + 2.6 * a.sin()), h + 0.48, ring * k * a.cos())
        }));
    }
    pipe.push(pipe[0]);
    b.pipe(white, &pipe, 0.13, sides.min(10));
}

/// Light rail's canopy: a flat white deck on tapered ribs.
fn flat_roof(b: &mut Builder, pal: &Palette, f: &Frame, count: i32, h: f32, wide: f32, fine: bool) {
    let len = count as f32 * MODULE;
    let white = pal.painted(rgb(0xe9ebe9));
    let sides = if fine { 14 } else { 5 };
    for i in 0..=count {
        let u = -len / 2.0 + i as f32 * MODULE;
        b.tube(
            white,
            f.at(u, 0.2, 0.0),
            f.at(u, h + 0.25, 0.0),
            0.14,
            0.14,
            sides,
            false,
        );
        b.tube(
            Skin::new(pal.steel, rgb(0x6f7173)),
            f.at(u, 0.0, 0.0),
            f.at(u, 0.27, 0.0),
            0.152,
            0.152,
            sides,
            true,
        );
        // Tapered ribs under the roof.
        for k in [-1.0f32, 1.0] {
            let q = [
                f.at(u, h - 0.45, 0.0),
                f.at(u, h + 0.12, wide * k),
                f.at(u, h + 0.2, wide * k),
                f.at(u, h + 0.2, 0.0),
            ];
            b.quad(white, q);
            b.quad(white, [q[1], q[0], q[3], q[2]]);
        }
    }
    let e = len / 2.0;
    b.bar(white, f, -e, e, h + 0.2, h + 0.27, -wide, wide, 0);
    for k in [-1.0f32, 1.0] {
        let line = [f.at(-e, h + 0.22, wide * k), f.at(e, h + 0.22, wide * k)];
        b.pipe(white, &line, 0.11, sides.min(8));
        let n = if fine { 14 } else { 6 };
        let ring: Vec<Vec3> = (0..=n)
            .map(|i| {
                let a = PI * i as f32 / n as f32;
                f.at(k * (e + 2.6 * a.sin()), h + 0.22, wide * a.cos())
            })
            .collect();
        b.pipe(white, &ring, 0.11, sides.min(8));
    }
    let mut u = -e + 2.0;
    while u < e - 1.0 {
        let lamp = pal.lamp(Lamp::Ceiling);
        b.rect(
            lamp,
            &f.shelf(u, h + 0.19, 0.5),
            -0.6,
            0.6,
            -0.05,
            0.05,
            0.0,
        );
        u += MODULE / 2.0;
    }
}

/// How far a roof reaches from the posts toward the track and away.
fn reach(both: bool) -> [f32; 2] {
    if both { [2.6, 2.6] } else { [3.2, 0.7] }
}

/// Arc of a circle over a span.
#[derive(Clone, Copy)]
struct Arc {
    half: f32,
    foot: f32,
    rise: f32,
}

impl Arc {
    fn radius(self) -> f32 {
        (self.half * self.half + self.rise * self.rise) / (2.0 * self.rise)
    }

    /// Greatest angle from the top.
    fn reach(self) -> f32 {
        let a = (self.half / self.radius()).min(1.0).asin();
        if self.rise > self.half { PI - a } else { a }
    }

    /// Position across and height, at an angle from the top.
    fn at(self, a: f32, lift: f32) -> (f32, f32) {
        let r = self.radius();
        let (sin, cos) = a.sin_cos();
        (
            (r + lift) * sin,
            self.foot + self.rise - r + (r + lift) * cos,
        )
    }
}

/// Steps from side to side of an arc.
fn steps(arc: Arc, n: usize) -> impl Iterator<Item = [f32; 2]> {
    let at = move |i: usize| arc.reach() * (2.0 * i as f32 / n as f32 - 1.0);
    (0..n).map(move |i| [at(i), at(i + 1)])
}

/// A tall vault toward the track, across two low vaults along the platform.
fn crossed(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    [front, back]: [f32; 2],
    Vaults { half, cross }: Vaults,
    name: &str,
    fine: bool,
) {
    let green = p.painted(DARK_GREEN);
    let sage = p.painted(SAGE);
    let cream = p.painted(rgb(0xe4dfca));
    let roof = Skin::new(Surface::MetalPanel.into(), rgb(0x9a9ea0));
    let sides = if fine { 12 } else { 4 };
    let n = if fine { 14 } else { 6 };
    let mid = (front - back) / 2.0;
    let wide = (front + back) / 2.0;
    let low = Arc {
        half: wide,
        foot: 2.85,
        rise: 0.75,
    };
    let high = Arc {
        half: 2.1,
        foot: 2.95,
        rise: 1.55,
    };
    for u in [-0.42 * half, 0.42 * half] {
        b.tube(
            Surface::ConcreteWall,
            f.at(u, 0.0, 0.0),
            f.at(u, 0.75, 0.0),
            0.22,
            0.22,
            sides,
            true,
        );
        b.tube(
            green,
            f.at(u, 0.7, 0.0),
            f.at(u, 3.0, 0.0),
            0.12,
            0.12,
            sides,
            true,
        );
        // Rods with a ball on top rise over the roof.
        b.tube(
            green,
            f.at(u, 3.0, 0.0),
            f.at(u, 5.3, 0.0),
            0.04,
            0.04,
            sides,
            true,
        );
        b.sphere(p.steel, f.at(u, 5.38, 0.0), 0.11, if fine { 10 } else { 4 });
        for d in [front * 0.85, -back * 0.85] {
            b.pipe(
                green,
                &[f.at(u, 2.2, 0.0), f.at(u, 2.7, d * 0.4), f.at(u, 2.85, d)],
                0.045,
                sides.min(8),
            );
        }
    }
    // A sheet of roof between two ends of an arc, from below and above.
    let mut vault = |arc: Arc, ends: [f32; 2], place: &dyn Fn(f32, f32, f32) -> Vec3| {
        for [a0, a1] in steps(arc, n) {
            let corner = |a: f32, along: f32, lift: f32| {
                let (x, v) = arc.at(a, lift);
                place(along, v, x)
            };
            for (skin, lift, up) in [(roof, 0.06, true), (cream, 0.0, false)] {
                let q = [
                    corner(a0, ends[0], lift),
                    corner(a0, ends[1], lift),
                    corner(a1, ends[1], lift),
                    corner(a1, ends[0], lift),
                ];
                let faces_up = (q[1] - q[0]).cross(q[3] - q[0]).dot(f.up) > 0.0;
                b.quad(
                    skin,
                    if faces_up == up {
                        q
                    } else {
                        [q[1], q[0], q[3], q[2]]
                    },
                );
            }
        }
        // Ribs under the roof, and standing seams on top.
        let count = if fine { 6 } else { 1 };
        for k in 0..=count {
            let along = ends[0] + (ends[1] - ends[0]) * k as f32 / count as f32;
            let line = |lift: f32| {
                let mut points: Vec<Vec3> = Vec::new();
                for i in 0..=n {
                    let a = arc.reach() * (2.0 * i as f32 / n as f32 - 1.0);
                    let (x, v) = arc.at(a, lift);
                    points.push(place(along, v, x));
                }
                points
            };
            if k % 2 == 0 {
                b.pipe(sage, &line(-0.03), 0.04, 4);
            }
            if fine {
                b.pipe(roof, &line(0.07), 0.02, 3);
            }
        }
    };
    let along = |u: f32, v: f32, x: f32| f.at(u, v, mid + x);
    if cross {
        vault(low, [-half, -1.9], &along);
        vault(low, [1.9, half], &along);
        let across = |d: f32, v: f32, x: f32| f.at(x, v, d);
        vault(high, [-back - 0.25, front + 0.25], &across);
    } else {
        vault(low, [-half, half], &along);
    }
    // Beams along the edges.
    for d in [-back, front] {
        b.bar(sage, f, -half, half, 2.72, 2.92, d - 0.06, d + 0.06, 0);
    }
    for e in [1.0f32, -1.0] {
        let g = Frame {
            o: f.at((half + 0.05) * e, 0.0, mid),
            r: -f.n * e,
            up: f.up,
            n: f.r * e,
        };
        named_arch(b, p, &g, low, name, n);
        if !cross {
            continue;
        }
        let d = if e > 0.0 { front + 0.3 } else { -back - 0.3 };
        let g = Frame {
            o: f.at(0.0, 0.0, d),
            r: f.r * e,
            up: f.up,
            n: f.n * e,
        };
        named_arch(b, p, &g, high, name, n);
    }
    for u in [-0.7f32, -0.22, 0.22, 0.7] {
        let c = f.at(u * half, 3.1, mid);
        b.disc(
            p.lamp(Lamp::Ceiling),
            c,
            -f.up,
            0.12,
            if fine { 10 } else { 4 },
        );
    }
}

/// Sign along the top of an arc: the name in red on cream, between red ends
/// with RTD's logo.
fn named_arch(b: &mut Builder, p: &Palette, f: &Frame, arc: Arc, name: &str, n: usize) {
    let red = p.painted(rgb(0xc4283a));
    let cream = p.painted(rgb(0xe6e1d2));
    let tall = 0.46;
    // The feet of a tall arch stay bare.
    let reach = arc.reach().min(1.9 / arc.radius()).max(arc.reach() * 0.62);
    let point = |a: f32, lift: f32, out: f32| {
        let (x, v) = arc.at(a, lift);
        f.at(x, v, out)
    };
    for i in 0..n {
        let [t0, t1] = [i, i + 1].map(|i| 2.0 * i as f32 / n as f32 - 1.0);
        let edge = (t0 + t1).abs() / 2.0 > 0.72;
        let [a0, a1] = [t0 * reach, t1 * reach];
        let q = |out: f32| {
            [
                point(a0, 0.02, out),
                point(a1, 0.02, out),
                point(a1, tall, out),
                point(a0, tall, out),
            ]
        };
        b.quad(if edge { red } else { cream }, q(0.06));
        let [a, c, d, e] = q(-0.06);
        b.quad(red, [c, a, e, d]);
        let (x, y) = (q(0.06), q(-0.06));
        b.quad(red, [x[3], x[2], y[2], y[3]]);
        b.quad(red, [x[1], x[0], y[0], y[1]]);
    }
    let upright = |a: f32, lift: f32| {
        let (sin, cos) = a.sin_cos();
        Frame {
            o: point(a, lift, 0.066),
            r: f.r * cos - f.up * sin,
            up: f.up * cos + f.r * sin,
            n: f.n,
        }
    };
    for a in [-0.86f32, 0.86] {
        p.logo(
            b,
            &upright(a * reach, tall / 2.0 + 0.01),
            Logo::OlderWhite,
            0.2,
        );
    }
    let text = name.to_uppercase();
    let size = 0.25;
    // Letters which would crowd become narrower, and the space goes last.
    let t = Text::new(Font::Narrow, size, rgb(0xc4283a)).stretch(1.12);
    let letters = p.measure(&t, &text);
    let r = arc.radius() + 0.1;
    let room = reach * r * 1.32;
    let squeeze = (room / letters).min(1.0);
    let gaps = text.chars().count() as f32;
    let gap = ((room - letters * squeeze) / gaps).min(0.14 * size);
    let width = letters + gap * gaps / squeeze;
    let mut pen = -width * squeeze / 2.0;
    for c in text.chars() {
        let w = p.measure(&t, &c.to_string()) * squeeze;
        let g = upright((pen + w / 2.0) / r, 0.13);
        pen += w + gap;
        p.label_within(b, &g, &c.to_string(), &t, w);
    }
}

/// Bands under both ends of a shelter, which tell the direction of the trains:
/// first at the end to the frame's right.
fn direction(b: &mut Builder, p: &Palette, f: &Frame, half: f32, w: f32, north: [bool; 2]) {
    let island = north[0] != north[1];
    for (e, north) in [1.0f32, -1.0].into_iter().zip(north) {
        let (color, text) = if north {
            (rgb(0x0f8f6c), "Northbound")
        } else {
            (rgb(0x1f5fb0), "Southbound")
        };
        let g = Frame {
            o: f.at((half - 0.15) * e, 2.62, 0.0),
            r: -f.n * e,
            up: f.up,
            n: f.r * e,
        };
        let u = w / 2.0;
        b.bar(p.painted(color), &g, -u, u, 0.0, 0.3, -0.04, 0.04, 0);
        // The word stands on the side of the track which it names.  On an
        // island, that is the left as riders walk in from either end.
        let left = island || e > 0.0;
        for (g, left) in [(g, left), (g.flipped(), !left)] {
            let (at, align) = if left {
                (0.16 - u, Align::Left)
            } else {
                (u - 0.16, Align::Right)
            };
            let t = Text::new(Font::Sans, 0.15, WHITE).align(align);
            p.label(b, &g.moved(at, 0.08, 0.041), text, &t);
        }
    }
}

/// Ceiling of a dark grid in white frames on round columns, under the
/// Convention Center.
fn grid(s: &mut Site, d: &Deck, calls: &[Call]) {
    /// Meters from the platform up into the slabs, which hide the ends of columns
    /// and rods.
    const OVERHEAD: f32 = 7.5;
    let heading = d.toward.y.atan2(d.toward.x);
    let spine = if d.both { 0.0 } else { d.spine() * 0.4 };
    let bays = ((d.half.x * 2.0 / 14.0).floor() as i32).max(2);
    let step = d.half.x * 2.0 / bays as f32;
    // The ends of the platforms lie in front of the hall.
    let front = convention::front();
    let shift = s.origin.truncate().as_vec2();
    let covered =
        |p: Vec3| front.is_some_and(|[at, inward]| (p.truncate() + shift - at).dot(inward) > 0.2);
    for i in 0..bays {
        let along = (i as f32 + 0.5) * step - d.half.x;
        let mid = d.at(along, spine);
        if !d.holds(mid) {
            continue;
        }
        let f = Frame::facing(s.local(mid), heading);
        let pal = &s.lib.palette;
        let column = if covered(f.o) { OVERHEAD } else { 5.6 };
        let white = pal.painted(rgb(0xcfd1cc));
        let dark = pal.painted(rgb(0x4b4338));
        let deep = (d.half.y - 0.3).clamp(1.2, 2.6);
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            b.tube(
                Surface::ConcreteWall,
                f.at(0.0, 0.0, 0.0),
                f.at(0.0, column, 0.0),
                0.5,
                0.5,
                if fine { 20 } else { 6 },
                true,
            );
            let u = step / 2.0 - 0.6;
            let v = if i % 2 == 0 { 3.55 } else { 3.75 };
            for (a, c, e, g) in [
                (-u, u, deep - 0.08, deep),
                (-u, u, -deep, -deep + 0.08),
                (-u, -u + 0.08, -deep, deep),
                (u - 0.08, u, -deep, deep),
            ] {
                b.bar(white, &f, a, c, v, v + 0.3, e, g, 0);
            }
            if !fine {
                b.bar(dark, &f, -u, u, v + 0.05, v + 0.1, -deep, deep, 0);
                continue;
            }
            let rib = 0.4;
            for k in 1..(2.0 * u / rib) as i32 {
                let x = -u + k as f32 * rib;
                b.bar(
                    dark,
                    &f,
                    x - 0.015,
                    x + 0.015,
                    v + 0.03,
                    v + 0.18,
                    -deep,
                    deep,
                    0,
                );
            }
            for k in 1..(2.0 * deep / rib) as i32 {
                let x = -deep + k as f32 * rib;
                b.bar(dark, &f, -u, u, v + 0.03, v + 0.18, x - 0.015, x + 0.015, 0);
            }
            for x in [-u * 0.5, u * 0.5] {
                b.disc(
                    pal.lamp(Lamp::Ceiling),
                    f.at(x, v + 0.02, 0.0),
                    -f.up,
                    0.14,
                    12,
                );
            }
            let steel = rgb(0x77756f);
            let place = |k: i32, n: i32, reach: f32| reach * (2.0 * k as f32 / n as f32 - 1.0);
            let columns = (2.0 * u / 1.5).round() as i32;
            let rows = (2.0 * deep / 1.3).round() as i32;
            for k in 0..=columns {
                let x = place(k, columns, u - 0.3);
                for row in 0..=rows {
                    let out = place(row, rows, deep - 0.2);
                    let foot = f.at(x, v + 0.18, out);
                    if !covered(foot) || Vec2::new(x, out).length() < 0.6 {
                        continue;
                    }
                    let head = f.at(x, OVERHEAD, out);
                    pal.rod(b, steel, [foot, head], 0.014);
                    // Braces between some of the outer rods.
                    if k % 3 == 1 && k < columns && row % rows == 0 {
                        let next = f.at(place(k + 1, columns, u - 0.3), v + 0.18, out);
                        pal.rod(b, steel, [next, head], 0.007);
                    }
                }
            }
        }
        // The hall above keeps the daylight out, and photos show the lamps on
        // at noon.
        let below = 3.4;
        let at = f.at(0.0, below, 0.0).as_dvec3() + s.origin;
        let light = Light::point(at, kelvin(3800.0), 900.0, 18.0);
        s.out.always.push(light.in_hall(below));
        // Daylight comes in at the sides, and here adds up from both platforms.
        let at = f.at(0.0, 2.8, d.half.y).as_dvec3() + s.origin;
        s.out.always.push(Light::daylight(at, 0.004, 28.0));
        if i % 2 == 1 {
            let north = d.bounds.first().is_none_or(|b| b.north);
            let words = if north { "Northbound" } else { "Southbound" };
            let sign = f.moved(2.2, 2.6, 0.0).turned(PI / 2.0);
            for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
                signs::plain(b, pal, &sign, words, [1.7, 0.5], fine);
                signs::rods(b, pal, &sign.moved(0.0, 0.5, 0.0), [-0.6, 0.6], 0.5);
            }
            led(
                &mut s.near,
                pal,
                &f.moved(-2.6, 2.75, 0.0).turned(PI / 2.0),
                calls,
            );
        }
        let bench = f.at(2.6, 0.0, 0.0) + s.origin.as_vec3();
        s.add(Item::Bench, bench, heading);
    }
}

/// Glass wind screens between the posts.
fn screens(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    style: Style,
    posts: [f32; 2],
    both: bool,
    art: Option<&[u32]>,
) {
    let frame = p.painted(style.frame);
    let (u0, u1) = (posts[0] + 0.12, posts[1] - 0.12);
    let gap = if both { (u1 - u0) * 0.5 } else { 0.0 };
    for (a, z) in [
        (u0, u0 + (u1 - u0 - gap) / 2.0),
        (u1 - (u1 - u0 - gap) / 2.0, u1),
    ] {
        match art {
            Some(colors) => mosaic(b, p, f, [a, z, 0.45, 2.3], colors),
            None => b.rect(p.clear, f, a, z, 0.45, 2.3, 0.0),
        }
        for v in [0.42, 1.35, 2.3] {
            b.bar(frame, f, a, z, v - 0.025, v + 0.025, -0.03, 0.03, 0);
        }
        b.bar(frame, f, z - 0.03, z + 0.03, 0.0, 2.32, -0.03, 0.03, 0);
    }
}

/// Colors of a station's art glass.
fn art(name: &str) -> Option<&'static [u32]> {
    let on = |list: &[&str]| list.iter().any(|n| name.contains(n));
    if on(&["38th & Blake", "40th", "41st", "Peoria"]) {
        return Some(&TEAL);
    }
    let bright = [
        "Belleview",
        "Yale",
        "Dayton",
        "Nine Mile",
        "University of Denver",
        "County Line",
        "Dry Creek",
        "Arapahoe",
        "Orchard",
        "Southmoor",
        "Louisiana",
        "Fitzsimons",
    ];
    (on(&bright) || matches!(name, "Colorado" | "Lincoln")).then_some(&ART)
}

/// Diamonds of tinted glass between `[u0, u1, v0, v1]`.
fn mosaic(b: &mut Builder, p: &Palette, f: &Frame, [u0, u1, v0, v1]: [f32; 4], colors: &[u32]) {
    let n = ((u1 - u0) / 0.62).ceil().max(1.0) as usize;
    let (du, dv) = ((u1 - u0) / n as f32, (v1 - v0) / 3.0);
    for i in 0..n {
        for k in 0..3 {
            let (u, v) = (u0 + i as f32 * du, v0 + k as f32 * dv);
            let rise = (i + k) % 2 == 0;
            let at = |x: f32, y: f32| f.at(u + x * du, v + y * dv, 0.0);
            let [a, c, d, e] = [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)];
            // Bands of color climb across the panes.
            let tone = |j: usize| {
                let c = colors[(i * 2 + k * 3 + j) / 2 % colors.len()];
                Skin::new(p.frosted, rgb(c))
            };
            let [x, y] = if rise {
                [[a, c, d], [a, d, e]]
            } else {
                [[a, c, e], [c, d, e]]
            };
            b.tri(tone(0), x);
            b.tri(tone(1), y);
        }
    }
}

/// Next train in red lights.
fn led(b: &mut Builder, p: &Palette, f: &Frame, calls: &[Call]) {
    let Some(c) = calls.first() else { return };
    let (w, h) = (1.5, 0.24);
    let u = w / 2.0;
    b.bar(p.painted(BLACK), f, -u, u, 0.0, h, -0.1, 0.1, 0);
    let t = Text::new(Font::Highway, 0.12, rgb(0xff3a1e)).ink(Ink::Lit);
    for f in [*f, f.flipped()] {
        let line = format!("{} {}", c.route, stops::title(&c.headsign));
        let start = f.moved(-u + 0.06, 0.06, 0.104);
        p.label_within(b, &start, &line, &t.align(Align::Left), 1.0);
        let t = t.align(Align::Right);
        p.label(b, &f.moved(u - 0.06, 0.06, 0.104), "06", &t);
    }
    b.tube(
        p.painted(BLACK),
        f.at(0.0, h, 0.0),
        f.at(0.0, h + 0.5, 0.0),
        0.02,
        0.02,
        4,
        false,
    );
}

const FARES: [&[&str]; 2] = [
    &["FARE", "PAID", "ZONE"],
    &[
        "VALID TICKET OR",
        "PASS REQUIRED",
        "WITHIN THE STATION",
        "CRS 18-4-802",
    ],
];
const RULES: [&[&str]; 2] = [
    &[],
    &[
        "CROSS ONLY AT",
        "DESIGNATED",
        "CROSSINGS",
        "",
        "STAND BEHIND",
        "YELLOW",
        "WARNING STRIP",
        "UNTIL THE",
        "TRAIN STOPS",
    ],
];

/// Ways from a place on a platform to the buses and the parking lot.
fn ways_out(s: &Site, from: Vec2) -> Vec<(Vec2, &'static str)> {
    let near = |points: &mut dyn Iterator<Item = Vec2>| {
        let ways = points.map(|q| q - from).filter(|v| v.length() < 160.0);
        ways.min_by(|a, b| a.length().total_cmp(&b.length()))
    };
    let tile = s.input.tile;
    let gates = tile.props.iter().filter_map(|p| match &p.kind {
        PropKind::BusStopSign { stop } => {
            s.service.stop(stop)?.gate.as_ref()?;
            Some(Vec2::new(p.pos[0], p.pos[1]))
        }
        _ => None,
    });
    let lots = tile.areas.iter().filter(|a| a.kind == AreaKind::Parking);
    let lots = lots.map(|a| bounding_box(&ring(&a.shape.outer)).0);
    let buses = near(&mut { gates });
    let cars = near(&mut { lots });
    let to = |way: Option<Vec2>, words| way.map(|w| (w, words));
    [to(buses, "To Buses"), to(cars, "To Parking")]
        .into_iter()
        .flatten()
        .collect()
}

fn furnish(
    s: &mut Site,
    d: &Deck,
    shades: &[Shade],
    rises: &[Rise],
    style: Style,
    name: &str,
    calls: &[Call],
) {
    let heading = d.toward.y.atan2(d.toward.x);
    let spine = d.spine();
    let n = ((d.half.x * 2.0 - 6.0) / 17.0).floor().max(1.0) as i32;
    for i in 0..n {
        let along = (i as f32 - (n - 1) as f32 / 2.0) * 17.0 + 8.0;
        let along = d.clear(along, true);
        let out = spine - if d.both { 0.0 } else { 0.4 };
        let p = d.at(along, out);
        let mut covered = shades.iter().chain(rises.iter().map(|r| &r.shade));
        if !d.holds(p) || covered.any(|c| c.covers(along, out)) {
            continue;
        }
        let p = grates::clear(p);
        crate::props::lamp_post(s, post(name, style, calls), p, heading + PI / 2.0);
        let text = if i % 2 == 0 { FARES } else { RULES };
        let f = Frame::facing(s.local(p), heading).moved(0.0, 2.05, 0.1);
        signs::notice(&mut s.near, &s.lib.palette, &f, text, true);
        signs::notice(&mut s.far, &s.lib.palette, &f, text, false);
    }
    for end in [-1.0f32, 1.0] {
        let along = d.clear(end * (d.half.x - 16.0).max(2.0), false);
        let along = if style.roof == Roof::Strip && light_rail(calls) {
            open_bay(d, along)
        } else {
            along
        };
        let near = |r: &&Rise| (r.shade.middle.x - along).abs() < r.shade.half.x + 1.5;
        let along = (rises.iter().find(near))
            .map_or(along, |r| r.shade.middle.x - end * (r.shade.half.x + 2.5));
        let p = d.at(along, spine * BOARD);
        if !d.holds(p) {
            continue;
        }
        let f = Frame::facing(s.local(p), heading + PI / 2.0 * end);
        let ways = if end > 0.0 {
            ways_out(s, p.truncate())
        } else {
            Vec::new()
        };
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            if ways.is_empty() {
                signs::timetable(b, &s.lib.palette, &f, &d.title, calls, fine);
            } else {
                signs::wayfinding(b, &s.lib.palette, &f, &ways, fine);
            }
        }
    }
    if d.signs == Signs::Names {
        names(s, d, shades, rises);
    }
}

/// Name signs on posts beyond the canopies, and a pillar near one end.
fn names(s: &mut Site, d: &Deck, shades: &[Shade], rises: &[Rise]) {
    let heading = d.toward.y.atan2(d.toward.x);
    let end = |k: f32| {
        let reach = |c: &Shade| k * c.middle.x + c.half.x;
        let last = shades.iter().map(reach).reduce(f32::max);
        k * last.map_or(d.half.x * 0.5, |u| u + 3.1)
    };
    let places = [(end(-1.0), true), (end(1.0), true), (d.half.x - 6.0, false)];
    for (along, sign) in places {
        let along = d.clear(along, true);
        let p = d.at(along, d.spine());
        let mut covered = shades.iter().chain(rises.iter().map(|r| &r.shade));
        if !d.holds(p) || covered.any(|c| c.covers(along, d.spine())) {
            continue;
        }
        let f = Frame::facing(s.local(p), heading);
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            if sign {
                signs::standing(b, &s.lib.palette, &f, &d.title, fine);
            } else {
                let g = f.turned(PI / 2.0);
                signs::pillar(b, &s.lib.palette, &g, &d.title, fine);
            }
        }
    }
}

/// Lamp of the station's line.
fn post(name: &str, style: Style, calls: &[Call]) -> Item {
    let (color, head) = match style.roof {
        Roof::Arch | Roof::Crossed => (0x1e3a34, PlatformHead::Cone),
        Roof::Strip => (0xe8eae8, PlatformHead::Discs),
        Roof::Hung => (0xe8eae8, PlatformHead::Boxes),
        Roof::Flat(_) => (0x6d7376, PlatformHead::Boxes),
        Roof::Gable if name.contains("University of Denver") => (0x7c1f2c, PlatformHead::Boxes),
        Roof::Gable if calls.iter().any(|c| c.route == "W") => (0x23272a, PlatformHead::Bells),
        _ => (0x23272a, PlatformHead::Boxes),
    };
    Item::Platform { color, head }
}

/// Mesh fence between the tracks at the stations off the streets, and the
/// bumpers where the tracks end.
fn divide(s: &mut Site, d: &Deck, name: &str) {
    let terminal = name.contains("Downing");
    // Each of the two platforms looks at the same fence.
    let first = d.toward.dot(Vec2::new(0.3, 1.0)) > 0.0;
    if !(terminal || name.contains("Auraria")) || !first {
        return;
    }
    let steps = (d.half.x * 2.0 / 2.5) as i32;
    let middle = |s: &Site, u: f32| -> Option<[Vec3; 2]> {
        let edge = d.at(u, d.half.y);
        let tracks = s.streets.tracks(edge.truncate(), 9.0);
        let near = tracks.first()?.point;
        let far = tracks.iter().find(|t| {
            let gap = t.point.truncate().distance(near.truncate());
            (3.0..6.0).contains(&gap)
        })?;
        Some([near, far.point])
    };
    let posts: Vec<Vec3> = (0..=steps)
        .filter_map(|i| {
            let [a, b] = middle(s, -d.half.x + 2.5 * i as f32)?;
            Some(s.local((a + b) / 2.0))
        })
        .collect();
    // Near a crossover, the second track found may be another one.
    let straight = |w: &&[Vec3]| {
        let step = (w[1] - w[0]).truncate();
        step.length() < 4.0 && step.perp_dot(d.axis).abs() < 0.4
    };
    let pal = &s.lib.palette;
    let (black, mesh) = (pal.painted(BLACK), Skin::new(pal.chain_link, rgb(0x202020)));
    let up = Vec3::Z * 1.25;
    for w in posts.windows(2).filter(straight) {
        let q = [w[0], w[1], w[1] + up, w[0] + up];
        for b in [&mut s.near, &mut s.far] {
            b.quad(mesh, q);
            b.quad(mesh, [q[1], q[0], q[3], q[2]]);
            b.tube(black, w[0], w[0] + up, 0.03, 0.03, 5, true);
        }
        s.near
            .tube(black, w[0] + up, w[1] + up, 0.02, 0.02, 4, false);
    }
    if !terminal {
        return;
    }
    let north = if d.axis.y > 0.0 { d.axis } else { -d.axis };
    let Some(starts) = middle(s, d.half.x * north.dot(d.axis).signum()) else {
        return;
    };
    let yellow = pal.painted(YELLOW);
    for start in starts {
        let on = |k: i32| start.truncate() + north * (0.5 * k as f32);
        let ends = |k: &i32| {
            let tracks = s.streets.tracks(on(*k), 2.0);
            tracks.first().is_none_or(|t| t.distance > 0.8)
        };
        let Some(end) = (1..80).find(ends) else {
            continue;
        };
        let o = s.local(on(end - 1).extend(start.z));
        let across = north.perp().extend(0.0);
        let back = north.extend(0.0) * 1.3;
        for b in [&mut s.near, &mut s.far] {
            let beam = o + Vec3::Z * 0.95;
            b.tube(
                yellow,
                beam - across * 1.2,
                beam + across * 1.2,
                0.13,
                0.13,
                6,
                true,
            );
            for side in [-0.75, 0.75] {
                let foot = o + across * side;
                b.tube(yellow, foot, foot + Vec3::Z * 0.95, 0.09, 0.09, 6, true);
                b.tube(
                    yellow,
                    foot + back,
                    foot + Vec3::Z * 0.9,
                    0.08,
                    0.08,
                    6,
                    true,
                );
                b.tube(
                    yellow,
                    foot,
                    o - across * side + Vec3::Z * 0.9,
                    0.06,
                    0.06,
                    6,
                    true,
                );
            }
        }
    }
}

/// Ramps to the first door of a light rail train, at the leading end of each
/// boarding side.
fn blocks(s: &mut Site, d: &Deck, style: Style, name: &str) {
    for b in high_blocks(d, style, s.input.surface) {
        let f = b.frame(s);
        if b.block.fold {
            folded_block(s, &f, b.block);
        } else {
            high_block(s, &f, b.block);
        }
        if b.block.roof {
            landing_roof::draw(s, &b, name);
        }
    }
}

/// The ramps of a platform which light rail trains serve.
pub(super) fn ramps(
    shared: &shared::Deck,
    streets: &Streets,
    service: &Service,
    surface: &TileSurface,
) -> Vec<Standing> {
    let (center, _, half) = bounding_box(&shared.outline);
    let edges = boarding(streets, &shared.outline);
    if half.x < 8.0 || edges.is_empty() || union::crew(center, half) {
        return Vec::new();
    }
    plan(service, shared, &edges)
        .filter(|p| !p.commuter)
        .map_or_else(Vec::new, |p| high_blocks(&p.deck, p.style, surface))
}

fn high_blocks(d: &Deck, style: Style, surface: &TileSurface) -> Vec<Standing> {
    /// Meters from the front of a train back to the middle of the door.
    const DOOR: f32 = 2.6;
    let strip = style.roof == Roof::Strip && d.ways.is_empty();
    let known = !strip && !matches!(style.roof, Roof::Crossed | Roof::Grid);
    if !known && (d.half.y < 1.4 || d.half.x < 25.0) {
        return Vec::new();
    }
    let brick = matches!(style.roof, Roof::Arch);
    let block = HighBlock {
        brick,
        railing: match style.roof {
            Roof::Strip => HighBlock::PALE,
            Roof::Arch | Roof::Crossed => DARK_GREEN,
            _ => HighBlock::PLAIN.railing,
        },
        ..HighBlock::PLAIN
    };
    // The side, the edge there, which way the ramp leads up along the platform,
    // and where the landing ends.
    let at = |w: &Way| {
        let r = w.ramp;
        let block = HighBlock {
            landing: r.landing,
            ramp: r.ramp,
            fold: r.fold,
            roof: r.roof,
            door: (r.from - DOOR).abs(),
            ..block
        };
        let sign = if r.ahead { -1.0 } else { 1.0 };
        (
            w.side,
            w.seat,
            sign * w.end,
            w.end * (w.mark - r.from),
            block,
        )
    };
    type End = (f32, (f32, Vec2), f32, f32, HighBlock);
    let ends: Vec<End> = if strip {
        // Trains keep right of the island, so the leading end is on the left of
        // a rider who faces the track.
        let sides: &[f32] = if d.both { &[1.0, -1.0] } else { &[1.0] };
        let end = |&side: &f32| {
            let sign = (d.toward * side).perp().dot(d.axis).signum();
            (
                side,
                (d.half.y, d.axis),
                sign,
                sign * (d.half.x - 3.0),
                block,
            )
        };
        sides.iter().map(end).collect()
    } else {
        d.ways.iter().map(at).collect()
    };
    let place = |(side, (edge, axis), sign, start, block): End| {
        let across = axis.perp();
        let out = across * across.dot(d.toward).signum() * side;
        // Track 11's stands across the track, under the FreeRide's canopy.
        if matches!(style.roof, Roof::Strip) && out.x > 0.0 {
            return None;
        }
        let edge = edge - 0.12;
        let corner = d.at(start, side * edge);
        let lead = axis * sign;
        let foot = corner.truncate()
            - lead * (block.landing + block.ramp)
            - out * (HighBlock::WIDTH / 2.0);
        let foot = foot.extend(d.top);
        let at = foot.truncate().as_dvec2();
        let level = d.shared.height(at);
        let low = match surface.below_decks(at, level, 2.5) {
            Some(g) if !d.holds(foot) => (g.z - level).clamp(-0.5, 0.0) as f32,
            _ => 0.0,
        };
        Some(Standing {
            corner,
            lead,
            to_track: out,
            block: HighBlock { low, ..block },
        })
    };
    ends.into_iter().filter_map(place).collect()
}

/// Ramp up to a car's floor which turns back at a round end, on a frame which
/// faces the track, with the landing at the origin and the round end to the left.
fn folded_block(s: &mut Site, f: &Frame, block: HighBlock) {
    let HighBlock { landing, low, .. } = block;
    let (h, wide) = (RISE, 2.0 * LANE);
    let Fold {
        tip,
        turn,
        foot,
        mid,
    } = block.folded();
    s.ramps.push(Ramp {
        corner: f.o.truncate() + s.origin.truncate().as_vec2(),
        along: -f.r.truncate(),
        to_track: f.n.truncate(),
        size: Vec2::new(tip, wide),
    });
    let pal = &s.lib.palette;
    let deck = Skin::new(Surface::Sidewalk.into(), rgb(0xf2f0ea));
    let concrete = Skin::from(Surface::ConcreteWall);
    let steel = pal.painted(rgb(0x25292a));
    let green = pal.painted(DARK_GREEN);
    let flip = f.r.cross(f.up).dot(f.n) < 0.0;
    let quad = |b: &mut Builder, s: Skin, q: [Vec3; 4]| {
        b.quad(s, if flip { [q[1], q[0], q[3], q[2]] } else { q });
    };
    let v = |t: f32, z: f32, d: f32| f.at(-t, z, d);
    for (b, n) in [(&mut s.near, 12), (&mut s.far, 5)] {
        // Tops of the landing, the lanes, and the turn.
        for ([t0, t1], [z0, z1], [d0, d1]) in [
            ([0.0, landing], [h, h], [0.0, -LANE]),
            ([landing, turn], [h, mid], [0.0, -LANE]),
            ([foot, turn], [0.0, mid], [-LANE, -wide]),
        ] {
            let q = [v(t1, z1, d0), v(t0, z0, d0), v(t0, z0, d1), v(t1, z1, d1)];
            quad(b, deck, q);
        }
        let edge: Vec<(f32, f32)> = [(turn, 0.0)]
            .into_iter()
            .chain(block.bend(n, 0.0))
            .chain([(turn, -wide)])
            .collect();
        for w in edge.windows(2) {
            let [p, q] = [w[0], w[1]].map(|(t, d)| v(t, mid, d));
            let c = v(turn, mid, -LANE);
            b.tri(deck, if flip { [c, p, q] } else { [c, q, p] });
        }
        let strip = Skin::new(Surface::TactilePaving.into(), YELLOW);
        let z = h + 0.008;
        let q = [
            v(landing, z, 0.0),
            v(0.0, z, 0.0),
            v(0.0, z, -0.6),
            v(landing, z, -0.6),
        ];
        quad(b, strip, q);
        let mut wall = |skin: Skin, p: (f32, f32, f32), q: (f32, f32, f32), down: Option<f32>| {
            let bottom = |z: f32| down.map_or(low, |d| z - d);
            let q = [
                v(q.0, bottom(q.1), q.2),
                v(p.0, bottom(p.1), p.2),
                v(p.0, p.1, p.2),
                v(q.0, q.1, q.2),
            ];
            quad(b, skin, q);
        };
        // Around the landing and the first lane, from the wall between lanes.
        let sides = [
            (turn, mid, -LANE),
            (landing, h, -LANE),
            (0.0, h, -LANE),
            (0.0, h, 0.0),
            (landing, h, 0.0),
            (turn, mid, 0.0),
        ];
        for w in sides.windows(2) {
            wall(concrete, w[0], w[1], None);
        }
        wall(concrete, (turn, mid, -wide), (foot, 0.0, -wide), None);
        // A steel shell with a green lip closes the turn.
        for w in edge.windows(2) {
            let [p, q] = [w[0], w[1]].map(|(t, d)| (t, mid, d));
            wall(green, p, q, Some(0.09));
            wall(steel, (p.0, mid - 0.09, p.2), (q.0, mid - 0.09, q.2), None);
        }
    }
    for path in block.rails() {
        let path: Vec<Vec3> = path.into_iter().map(|(t, z, d)| v(t, z, d)).collect();
        bent_railing(&mut s.near, &mut s.far, pal, DARK_GREEN, &path);
    }
    let sign = f.at(-landing - 0.2, 0.0, -wide - 0.05);
    access_sign(s, f, sign);
}

/// Ramp up to a car's floor, on a frame which faces the track, with the high
/// end at the origin and the ramp to the left.
pub(super) fn high_block(s: &mut Site, f: &Frame, block: HighBlock) {
    let HighBlock {
        brick,
        railing,
        landing,
        ramp,
        low,
        ..
    } = block;
    let wall: Skin = if brick {
        Surface::BrickRed.into()
    } else {
        Surface::ConcreteWall.into()
    };
    // Landing at the car's floor, and a ramp behind.
    let (h, w) = (RISE, HighBlock::WIDTH);
    s.ramps.push(Ramp {
        corner: f.o.truncate() + s.origin.truncate().as_vec2(),
        along: -f.r.truncate(),
        to_track: f.n.truncate(),
        size: Vec2::new(landing + ramp, w),
    });
    let pal = &s.lib.palette;
    let deck = Skin::new(Surface::Sidewalk.into(), rgb(0xf2f0ea));
    // The frame's right may point either way around; keep faces outward.
    let flip = f.r.cross(f.up).dot(f.n) < 0.0;
    let quad = |b: &mut Builder, s: Skin, q: [Vec3; 4]| {
        b.quad(s, if flip { [q[1], q[0], q[3], q[2]] } else { q });
    };
    for b in [&mut s.near, &mut s.far] {
        let v = |u: f32, z: f32, d: f32| f.at(u, z, d);
        // Tops.
        quad(
            b,
            deck,
            [
                v(-landing, h, 0.0),
                v(0.0, h, 0.0),
                v(0.0, h, -w),
                v(-landing, h, -w),
            ],
        );
        quad(
            b,
            deck,
            [
                v(-landing - ramp, low, 0.0),
                v(-landing, h, 0.0),
                v(-landing, h, -w),
                v(-landing - ramp, low, -w),
            ],
        );
        // Sides, front, and end.
        for (z, turn) in [(0.0, false), (-w, true)] {
            let q = [
                v(-landing, low, z),
                v(0.0, low, z),
                v(0.0, h, z),
                v(-landing, h, z),
            ];
            quad(b, wall, if turn { [q[1], q[0], q[3], q[2]] } else { q });
            let t = [
                v(-landing - ramp, low, z),
                v(-landing, low, z),
                v(-landing, h, z),
            ];
            b.tri(wall, if turn != flip { [t[1], t[0], t[2]] } else { t });
        }
        quad(
            b,
            wall,
            [
                v(0.0, 0.0, 0.0),
                v(0.0, 0.0, -w),
                v(0.0, h, -w),
                v(0.0, h, 0.0),
            ],
        );
        let strip = Skin::new(Surface::TactilePaving.into(), YELLOW);
        let e = 0.008;
        quad(
            b,
            strip,
            [
                v(-landing, h + e, 0.0),
                v(0.0, h + e, 0.0),
                v(0.0, h + e, -0.5),
                v(-landing, h + e, -0.5),
            ],
        );
    }
    for path in block.rails() {
        let path: Vec<Vec3> = path.into_iter().map(|(t, z, d)| f.at(-t, z, d)).collect();
        bent_railing(&mut s.near, &mut s.far, pal, railing, &path);
    }
    access_sign(s, f, f.at(-landing - 0.2, 0.0, -w - 0.02));
}

/// Blue wheelchair sign on a post beside a ramp.
fn access_sign(s: &mut Site, f: &Frame, foot: Vec3) {
    let pal = &s.lib.palette;
    s.near.tube(
        galvanized(),
        foot,
        foot + Vec3::Z * 2.6,
        0.022,
        0.022,
        6,
        true,
    );
    let h = f.n.y.atan2(f.n.x) + PI;
    let g = Frame::facing(foot + Vec3::Z * 2.15, h).moved(0.0, 0.0, 0.03);
    for g in [g, g.flipped().moved(0.0, 0.0, 0.05)] {
        s.near
            .rect(pal.sheeted(rgb(0x1f5fb0)), &g, -0.2, 0.2, 0.0, 0.4, 0.0);
        wheelchair(&mut s.near, pal, &g.moved(0.0, 0.0, 0.003));
    }
}

/// International symbol of access, 0.4 m square.
fn wheelchair(b: &mut Builder, p: &Palette, f: &Frame) {
    let white = p.sheeted(WHITE);
    let n = 12;
    let c = f.at(-0.015, 0.14, 0.0);
    for i in 0..n {
        // Three quarters of a wheel.
        let a = |i: usize| 2.2 + 4.3 * i as f32 / n as f32;
        let q = |a: f32, r: f32| c + f.r * a.cos() * r + f.up * a.sin() * r;
        let (a0, a1) = (a(i), a(i + 1));
        b.quad(white, [q(a0, 0.075), q(a0, 0.1), q(a1, 0.1), q(a1, 0.075)]);
    }
    b.disc(white, f.at(-0.03, 0.335, 0.0), f.n, 0.026, 10);
    b.rect(white, f, -0.045, -0.015, 0.16, 0.3, 0.0);
    b.rect(white, f, -0.03, 0.06, 0.225, 0.25, 0.0);
    b.rect(white, f, -0.03, 0.07, 0.15, 0.178, 0.0);
    b.rect(white, f, 0.05, 0.078, 0.06, 0.178, 0.0);
    b.rect(white, f, 0.05, 0.11, 0.05, 0.075, 0.0);
}
