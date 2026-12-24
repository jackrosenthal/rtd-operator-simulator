//! Rail platforms: the body, the yellow strip, canopies, high-block ramps,
//! and signs, in the style of the line.

use std::f32::consts::PI;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::network::Mode;
use rtd_core::world::{AreaKind, PropKind, RailKind};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::surface::platform as shared;

use super::{Call, Stop, freeride, short_name, stops, union};
use crate::kit::{
    Builder, Color, Frame, Skin, WHITE, bounding_box, contains, edge_distance, polygon, rgb, ring,
    skip,
};
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use crate::passage::Passage;
use crate::props::{Item, PlatformHead, Site, galvanized};
use crate::streets::Track;

const YELLOW: Color = rgb(0xffd25a);
const BLACK: Color = rgb(0x1c1e20);
const DARK_GREEN: Color = rgb(0x1e3a34);
const SAGE: Color = rgb(0xb4c6bd);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Roof {
    /// Corrugated barrel vault under a red arch with the station's name.
    Arch,
    /// Standing-seam gable.
    Gable(Color),
    /// Low metal vault.
    Vault(Color),
    /// Glass wing that tilts up toward the track.
    Wing,
    /// Metal butterfly on center posts.
    Butterfly(Color),
    /// Thin flat slab, the whole platform long.
    Flat(Color),
    /// Flat deck with skylights, hung from masts.
    Hung(Color),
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
    let black = rgb(0x23272a);
    if on(&["Peoria", "Central Park"]) {
        return s(rgb(0x20332b), Roof::Wing);
    }
    if commuter {
        return if on(&["72nd"]) {
            s(rgb(0xd8cdb2), Roof::Hung(rgb(0xd8cdb2)))
        } else if on(&["104th"]) {
            s(rgb(0x7d4a38), Roof::Hung(rgb(0xd9d8cc)))
        } else if on(&["112th"]) {
            s(rgb(0xa8764a), Roof::Butterfly(rgb(0xd2bd94)))
        } else if on(&["124th"]) {
            s(rgb(0xcdbb98), Roof::Gable(rgb(0x8d7a62)))
        } else if on(&["Arvada"]) {
            s(rgb(0x1f2a26), Roof::Gable(rgb(0x2c5a48)))
        } else if on(&["Ward"]) {
            s(rgb(0xb59f7c), Roof::Vault(rgb(0xc4b28e)))
        } else if on(&["88th"]) {
            s(rgb(0x2a5d86), Roof::Hung(rgb(0xdadfd6)))
        } else if on(&["61st"]) {
            s(rgb(0xc9cccc), Roof::Butterfly(rgb(0xa3a8aa)))
        } else if on(&["Denver Airport"]) {
            s(rgb(0x8d9396), Roof::Flat(rgb(0xc6cacb)))
        } else {
            s(black, Roof::Wing)
        };
    }
    if on(&["Yale", "Dayton", "Belleview", "Nine Mile", "Southmoor"]) {
        return s(rgb(0xe4e6e4), Roof::Hung(rgb(0xdfe2e1)));
    }
    if on(&["Sky Ridge", "Ridgegate", "Lone Tree", "Wadsworth"]) {
        return s(rgb(0xe4e6e4), Roof::Vault(rgb(0xdfe2e1)));
    }
    if on(&["University of Denver"]) {
        return s(rgb(0x5a1f24), Roof::Gable(rgb(0x6b2a2c)));
    }
    if on(&[
        "Florida",
        "Iliff",
        "2nd",
        "13th",
        "Colfax Station",
        "Fitzsimons",
        "Aurora",
    ]) {
        return s(rgb(0x2b2422), Roof::Vault(rgb(0x9c4a3c)));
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
        return s(black, Roof::Gable(rgb(0xc98a5a)));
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
        return s(rgb(0x1f2a26), Roof::Gable(rgb(0x3f7a66)));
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
    for l in &mut s.out.lights[mark.3..] {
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
    let near = service.rail(center, half.x + 40.0);
    let commuter = shared.kind == RailKind::CommuterRail;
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
    let edges = boarding(s, outline);
    if edges.is_empty() && serves_buses(s, outline) {
        curbside(s, outline, track.point.z);
        return;
    }
    solid(s, outline, foot, top);
    if crew {
        crew_lamps(s, center, axis, half.x, top);
        return;
    }
    let joint = joint(s, outline, &tracks);
    if let Some(q) = joint {
        solid(s, &q, foot, top + 0.03);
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
    let Some(stop) = near.first() else { return };
    let stop: &Stop = stop;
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
    let deck = Deck {
        shared,
        outline,
        center,
        axis,
        half,
        toward,
        top,
        both,
    };
    let rail = if commuter && !matches!(style.roof, Roof::Flat(_)) {
        BLACK
    } else {
        style.frame
    };
    guard(s, &deck, &edges, joint.as_ref(), rail);
    canopies(s, &deck, style, &name, &calls);
    furnish(s, &deck, style, &name, &calls, commuter);
    if !commuter {
        blocks(s, &deck, style, &tracks);
    }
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
    let flat = polygon(&local);
    let deck = top - o.z;
    let under = Passage::below(s.streets, local, s.origin, deck - 1.0);
    let bottom = union::roof(outline).map_or(foot - 1.2, |z| z.max(foot - 1.2));
    for b in [&mut s.near, &mut s.far] {
        let from = b.vertex_count();
        b.slab(concrete(outline[0]), &flat, bottom - o.z, top - o.z);
        if let Some(p) = &under {
            p.line(b);
            p.open(b, from);
        }
    }
}

/// Deck between two halves of one platform, which the map draws apart when an
/// elevator or stairs come up between them.  Reaches from the middle of this
/// half to the middle of the gap.
fn joint(s: &Site, outline: &[Vec2], tracks: &[Track]) -> Option<[Vec2; 4]> {
    let (center, axis, half) = bounding_box(outline);
    let across = axis.perp();
    s.input.tile.areas.iter().find_map(|a| {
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
        Some([p(lo, v0), p(hi, v0), p(hi, v1), p(lo, v1)])
    })
}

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
}

impl Deck<'_> {
    /// World point `along` the axis from the center and `out` toward the track.
    fn at(&self, along: f32, out: f32) -> Vec3 {
        (self.center + self.axis * along + self.toward * out).extend(self.top)
    }

    fn holds(&self, p: Vec3) -> bool {
        contains(self.outline, p.truncate())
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

fn boarding(s: &Site, outline: &[Vec2]) -> Vec<Edge> {
    let mut out = Vec::new();
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let d = (b - a).normalize_or_zero();
        if a.distance(b) < 2.0 {
            continue;
        }
        let beside = s
            .streets
            .tracks((a + b) / 2.0, 3.6)
            .iter()
            .any(|t: &Track| {
                t.dir.dot(d).abs() > 0.94
                    && (t.point.truncate() - (a + b) / 2.0).dot(d.perp()) < 0.0
            });
        if beside {
            out.push(Edge { a, b });
        }
    }
    out
}

/// Railing along the edges without a train.
fn guard(s: &mut Site, d: &Deck, boarding: &[Edge], joint: Option<&[Vec2; 4]>, color: Color) {
    let pal = &s.lib.palette;
    let skin = pal.painted(color);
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
        if joint.is_some_and(|q| contains(q, (a + b) / 2.0)) {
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
        railing(&mut s.near, &mut s.far, skin, p, q);
    }
}

/// Picket railing, 1.07 m tall.
pub(super) fn railing(near: &mut Builder, far: &mut Builder, skin: Skin, a: Vec3, b: Vec3) {
    let len = a.distance(b);
    let up = Vec3::Z;
    for z in [0.12, 0.95, 1.07] {
        near.tube(skin, a + up * z, b + up * z, 0.019, 0.019, 5, false);
    }
    for z in [0.12, 1.07] {
        far.tube(skin, a + up * z, b + up * z, 0.02, 0.02, 3, false);
    }
    let posts = (len / 1.8).ceil().max(1.0) as usize;
    for i in 0..=posts {
        let p = a.lerp(b, i as f32 / posts as f32);
        near.tube(skin, p, p + up * 1.07, 0.025, 0.025, 6, false);
        far.tube(skin, p, p + up * 1.07, 0.025, 0.025, 3, false);
    }
    let pickets = (len / 0.13) as usize;
    for i in 0..pickets {
        let p = a.lerp(b, (i as f32 + 0.5) / pickets as f32);
        near.tube(skin, p + up * 0.12, p + up * 0.95, 0.008, 0.008, 3, false);
    }
}

const MODULE: f32 = 9.0;

fn canopies(s: &mut Site, d: &Deck, style: Style, name: &str, calls: &[Call]) {
    // Canopies cover the middle of the platform, with gaps for the ramps.
    if style.roof == Roof::Strip {
        strip(s, d, name, calls);
        return;
    }
    if let Roof::Flat(color) = style.roof {
        slab(s, d, style.frame, color, name, calls);
        return;
    }
    let usable = d.half.x * 2.0 - 24.0;
    let count = ((usable / 26.0).floor() as i32).clamp(1, 4);
    for i in 0..count {
        let along = (i as f32 - (count - 1) as f32 / 2.0) * (usable / count as f32).min(34.0);
        let spine = d.spine();
        let mid = d.at(along, spine);
        if !d.holds(d.at(along, 0.0)) || !d.holds(mid) {
            continue;
        }
        let heading = d.toward.y.atan2(d.toward.x);
        let f = Frame::facing(s.local(mid), heading);
        let pal = &s.lib.palette;
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            canopy(b, pal, &f, style, d.both, name, fine);
        }
        // Station name and next trains, under the roof.
        let z = match style.roof {
            Roof::Arch => 2.75,
            _ => 2.6,
        };
        let sign = f
            .moved(0.0, z, if d.both { 0.0 } else { 0.9 })
            .turned(PI / 2.0);
        hanging_sign(&mut s.near, pal, &sign, name, calls);
        led(
            &mut s.near,
            pal,
            &f.moved(-3.2, 2.75, 0.8).turned(PI / 2.0),
            calls,
        );
        for k in [-2.6f32, 2.6] {
            let p = f.at(k, 0.0, if d.both { 0.55 } else { 0.35 });
            let world = p + s.origin.as_vec3();
            s.add(Item::Bench, world, heading);
            if d.both {
                let q = f.at(k, 0.0, -0.55) + s.origin.as_vec3();
                s.add(Item::Bench, q, heading + PI);
            }
        }
        let can = f.at(4.6, 0.0, 0.2) + s.origin.as_vec3();
        s.add(Item::TrashCan, can, heading);
    }
}

/// The airport's roof: one flat slab over the end of the platform beside the
/// station's hall, with closets at both ends.  The map splits the platform
/// into halves, and one of them draws the roof.
fn slab(s: &mut Site, d: &Deck, frame: Color, color: Color, name: &str, calls: &[Call]) {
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
        hanging_sign(&mut s.near, &s.lib.palette, &g, name, calls);
        let screen = f.moved(u - 3.0, 2.75, 0.0).turned(PI / 2.0);
        led(&mut s.near, &s.lib.palette, &screen, calls);
        for k in [0.0f32, 0.7] {
            let p = f.at(u + 3.0 + k, 0.0, 0.0) + s.origin.as_vec3();
            s.add(Item::TrashCan, p, 0.0);
        }
    }
}

/// White canopy that runs the whole platform and ends in rings.
fn strip(s: &mut Site, d: &Deck, name: &str, calls: &[Call]) {
    let light_rail = calls
        .iter()
        .any(|c| matches!(c.route.as_str(), "C" | "E" | "W" | "L" | "D"));
    let heading = d.toward.y.atan2(d.toward.x);
    let margin = if light_rail { 8.0 } else { 14.0 };
    let half = d.half.x - margin;
    if half < MODULE {
        return;
    }
    let count = (half * 2.0 / MODULE).floor() as i32;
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
        let g = f
            .moved(u, 2.75, 0.0)
            .turned(if light_rail { 0.0 } else { PI / 2.0 });
        let name = if light_rail { "Union Station" } else { name };
        hanging_sign(&mut s.near, &s.lib.palette, &g, name, calls);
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
            if d.both || turn == 0.0 {
                let p = f.at(u + 2.2, 0.0, k) + s.origin.as_vec3();
                s.add(Item::Bench, p, heading + turn);
            }
        }
        let can = f.at(u - 2.4, 0.0, 0.0) + s.origin.as_vec3();
        s.add(Item::TrashCan, can, heading);
    }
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
            let t = Text::new(Font::Sans, 0.1, WHITE).align(Align::Center);
            p.label_within(b, &g.moved(side * 0.42, 0.08, 0.0), name, &t, 0.6);
            let x = |u: f32, v: f32| g.at(side * u, v, 0.0);
            let tip = [x(0.78, 0.07), x(0.88, 0.13), x(0.78, 0.19)];
            let tip = if side > 0.0 {
                tip
            } else {
                [tip[1], tip[0], tip[2]]
            };
            b.tri(p.painted(WHITE), tip);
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

/// One canopy, `MODULE` meters long, on a frame that faces the track with the
/// posts at the origin.
fn canopy(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    style: Style,
    both: bool,
    name: &str,
    fine: bool,
) {
    let frame = p.painted(style.frame);
    let half = MODULE / 2.0;
    let sides = if fine { 12 } else { 4 };
    let posts = [-half + 1.3, half - 1.3];
    // How far the roof reaches toward the track and away.
    let (front, back) = if both { (2.6, 2.6) } else { (3.2, 0.7) };
    let footing = |b: &mut Builder, u: f32, d: f32| {
        b.bar(
            Surface::ConcreteWall,
            f,
            u - 0.24,
            u + 0.24,
            0.0,
            0.32,
            d - 0.24,
            d + 0.24,
            skip::BOTTOM,
        );
    };
    let lights = |b: &mut Builder, v: f32, d: f32| {
        for u in [-half * 0.5, half * 0.5] {
            let c = f.at(u, v, d);
            b.disc(
                p.lamp(Lamp::Ceiling),
                c,
                -f.up,
                0.12,
                if fine { 10 } else { 4 },
            );
        }
    };
    match style.roof {
        Roof::Strip | Roof::Flat(_) => {}
        Roof::Butterfly(color) => {
            let metal = Skin::new(Surface::MetalPanel.into(), color);
            let (reach, lift) = (3.0, 1.0);
            for u in posts {
                footing(b, u, 0.0);
                b.tube(
                    frame,
                    f.at(u, 0.3, 0.0),
                    f.at(u, 3.2, 0.0),
                    0.15,
                    0.13,
                    sides,
                    true,
                );
                for k in [-1.0f32, 1.0] {
                    let tip = f.at(u, 3.1 + lift * 0.9, k * reach * 0.9);
                    b.tube(frame, f.at(u, 2.7, 0.0), tip, 0.09, 0.04, 4, true);
                }
            }
            for k in [-1.0f32, 1.0] {
                let at = |u: f32, d: f32, v: f32| f.at(u, 3.12 + v + lift * d, k * reach * d);
                let q = |v: f32, w: f32| {
                    let q = [at(-w, 0.0, v), at(w, 0.0, v), at(w, 1.0, v), at(-w, 1.0, v)];
                    if k > 0.0 { [q[1], q[0], q[3], q[2]] } else { q }
                };
                b.quad(metal, q(0.12, half));
                let q = q(0.02, half);
                b.quad(metal, [q[1], q[0], q[3], q[2]]);
                b.pipe(frame, &[at(-half, 1.0, 0.07), at(half, 1.0, 0.07)], 0.07, 4);
                for u in [-half, half] {
                    b.pipe(frame, &[at(u, 0.0, 0.07), at(u, 1.0, 0.07)], 0.06, 4);
                }
            }
            screens(b, p, f, style, posts, both, None);
            lights(b, 3.05, 0.4);
        }
        Roof::Arch => {
            let white = p.painted(rgb(0xd9ddda));
            let red = p.painted(rgb(0xc4283a));
            for u in posts {
                footing(b, u, 0.0);
                b.tube(
                    frame,
                    f.at(u, 0.0, 0.0),
                    f.at(u, 3.1, 0.0),
                    0.14,
                    0.12,
                    sides,
                    true,
                );
                for d in [front * 0.8, -back * 0.8] {
                    b.pipe(
                        frame,
                        &[f.at(u, 2.3, 0.0), f.at(u, 3.0, d * 0.6), f.at(u, 3.15, d)],
                        0.05,
                        sides.min(8),
                    );
                }
            }
            // Vault along the platform.
            let mid = (front - back) / 2.0;
            let r = (front + back) / 2.0;
            let n = if fine { 14 } else { 6 };
            let at = |u: f32, i: usize, lift: f32| {
                let a = PI * i as f32 / n as f32;
                f.at(u, 3.1 + 0.85 * a.sin() + lift, mid + r * a.cos())
            };
            for i in 0..n {
                let q = [
                    at(-half, i, 0.0),
                    at(half, i, 0.0),
                    at(half, i + 1, 0.0),
                    at(-half, i + 1, 0.0),
                ];
                let roof = Skin::new(Surface::MetalCorrugated.into(), WHITE);
                b.quad(roof, q);
                b.quad(white, [q[1], q[0], q[3], q[2]].map(|v| v - f.up * 0.03));
            }
            // Red arch with the name, at both ends.
            for end in [1.0f32, -1.0] {
                let u = (half + 0.12) * end;
                for i in 0..n {
                    let q = [
                        at(u, i, -0.02),
                        at(u, i + 1, -0.02),
                        at(u, i + 1, 0.42),
                        at(u, i, 0.42),
                    ];
                    let out = f.r * end;
                    let turn = (q[1] - q[0]).cross(q[3] - q[0]).dot(out) > 0.0;
                    b.quad(red, if turn { q } else { [q[1], q[0], q[3], q[2]] });
                    b.quad(red, if turn { [q[1], q[0], q[3], q[2]] } else { q });
                }
                arched_name(b, p, f, name, u, end, [mid, r]);
            }
            lights(b, 3.0, mid);
        }
        Roof::Gable(color) | Roof::Vault(color) => {
            let metal = Skin::new(Surface::MetalPanel.into(), color);
            let mid = (front - back) / 2.0;
            let r = (front + back) / 2.0;
            for u in posts {
                footing(b, u, 0.0);
                b.bar(
                    frame,
                    f,
                    u - 0.13,
                    u + 0.13,
                    0.3,
                    3.0,
                    -0.13,
                    0.13,
                    skip::CAPS,
                );
                b.bar(frame, f, u - 0.1, u + 0.1, 2.9, 3.1, -back, front, 0);
                for d in [front * 0.7, -back * 0.7] {
                    b.pipe(
                        frame,
                        &[f.at(u, 2.2, 0.0), f.at(u, 2.95, d)],
                        0.05,
                        sides.min(6),
                    );
                }
            }
            for d in [front - 0.1, -back + 0.1] {
                b.bar(frame, f, -half, half, 3.08, 3.24, d - 0.07, d + 0.07, 0);
            }
            let vault = matches!(style.roof, Roof::Vault(_));
            let n = if vault { 10 } else { 2 };
            let at = |u: f32, i: usize| {
                let t = i as f32 / n as f32 * 2.0 - 1.0;
                let rise = if vault {
                    0.75 * (1.0 - t * t)
                } else {
                    1.15 * (1.0 - t.abs())
                };
                f.at(u, 3.24 + rise, mid - t * (r + 0.35))
            };
            let u = half + 0.4;
            for i in 0..n {
                let q = [at(-u, i), at(u, i), at(u, i + 1), at(-u, i + 1)];
                b.quad(metal, q);
                b.quad(frame, [q[1], q[0], q[3], q[2]].map(|v| v - f.up * 0.05));
                if fine {
                    // Standing seams.
                    let seams = 22;
                    for k in 0..=seams {
                        let t = k as f32 / seams as f32;
                        let (x, y) = (q[0].lerp(q[1], t), q[3].lerp(q[2], t));
                        let (e, up) = (f.r * 0.012, f.up * 0.04);
                        b.quad(metal, [x + e, y + e, y + e + up, x + e + up]);
                        b.quad(metal, [y - e, x - e, x - e + up, y - e + up]);
                    }
                }
            }
            lights(b, 3.05, mid);
            if art(name).is_some() {
                screens(b, p, f, style, posts, both, art(name));
            }
            // Trusses close the gable ends.
            if !vault && fine {
                for e in [-half, half] {
                    b.pipe(frame, &[at(e, 0), at(e, 1), at(e, 2)], 0.06, 4);
                    b.pipe(frame, &[f.at(e, 3.2, mid), at(e, 1)], 0.05, 4);
                }
            }
        }
        Roof::Wing => {
            let slope = |d: f32| 2.75 + (d + back) * 0.16;
            for u in posts {
                footing(b, u, 0.0);
                b.bar(
                    frame,
                    f,
                    u - 0.11,
                    u + 0.11,
                    0.3,
                    slope(0.0) + 0.1,
                    -0.16,
                    0.16,
                    skip::CAPS,
                );
                let q = |d: f32, v: f32| f.at(u, slope(d) + v, d);
                b.pipe(frame, &[q(-back, 0.0), q(front, 0.0)], 0.08, 4);
                b.pipe(frame, &[f.at(u, 1.9, 0.1), q(front * 0.6, -0.04)], 0.045, 4);
            }
            for d in [-back, 0.0, front * 0.5, front] {
                b.pipe(
                    frame,
                    &[
                        f.at(-half, slope(d) + 0.1, d),
                        f.at(half, slope(d) + 0.1, d),
                    ],
                    0.045,
                    4,
                );
            }
            b.quad(
                p.frosted,
                [
                    f.at(half, slope(-back) + 0.17, -back),
                    f.at(-half, slope(-back) + 0.17, -back),
                    f.at(-half, slope(front) + 0.17, front),
                    f.at(half, slope(front) + 0.17, front),
                ],
            );
            screens(b, p, f, style, posts, both, art(name));
            lights(b, 2.9, 0.3);
        }
        Roof::Hung(color) => {
            let slab = Skin::new(Surface::MetalPanel.into(), color);
            let tall = !name.contains("72nd");
            let solid = name.contains("88th") || name.contains("104th");
            for u in [-half + 1.0, 0.0, half - 1.0] {
                footing(b, u, 0.0);
                b.bar(
                    frame,
                    f,
                    u - 0.15,
                    u + 0.15,
                    0.3,
                    3.3,
                    -0.15,
                    0.15,
                    skip::CAPS,
                );
                // Ladders of steel hold the roof up by cables.
                let top = if solid {
                    6.2
                } else if tall {
                    6.9
                } else {
                    4.6
                };
                if solid {
                    b.bar(frame, f, u - 0.15, u + 0.15, 3.3, top, -0.15, 0.15, 0);
                }
                for k in [-0.24f32, 0.24] {
                    if solid {
                        break;
                    }
                    b.bar(
                        frame,
                        f,
                        u + k - 0.04,
                        u + k + 0.04,
                        3.3,
                        top,
                        -0.06,
                        0.06,
                        0,
                    );
                }
                let rungs = if fine && tall { 8 } else { 2 };
                for i in 0..=rungs {
                    if solid {
                        break;
                    }
                    let v = 3.75 + (top - 3.8) * i as f32 / rungs as f32;
                    b.bar(
                        frame,
                        f,
                        u - 0.22,
                        u + 0.22,
                        v - 0.1,
                        v + 0.1,
                        -0.03,
                        0.03,
                        0,
                    );
                }
                for d in [front * 0.85, -back * 0.85] {
                    for k in [-1.6f32, 1.6] {
                        b.pipe(
                            p.steel,
                            &[f.at(u, top, 0.0), f.at(u + k, 3.62, d)],
                            0.014,
                            3,
                        );
                    }
                }
            }
            if solid {
                // Pale panels at two heights, each with a dark rib around.
                let w = (half * 2.0 + 1.0) / 4.0;
                for k in 0..4 {
                    let u = -half - 0.5 + k as f32 * w;
                    let v = if k % 2 == 0 { 3.72 } else { 3.36 };
                    let reach = if k % 2 == 0 { 0.5 } else { 0.0 };
                    let (d0, d1) = (-back - 0.3, front + reach);
                    b.bar(slab, f, u - 0.2, u + w + 0.2, v, v + 0.12, d0, d1, 0);
                    b.bar(frame, f, u, u + w, v - 0.12, v, -0.08, 0.08, 0);
                }
            } else {
                b.bar(
                    slab,
                    f,
                    -half - 0.5,
                    half + 0.5,
                    3.35,
                    3.62,
                    -back,
                    front,
                    0,
                );
            }
            for k in 0..4 {
                let u = -half + 1.0 + k as f32 * (MODULE - 2.0) / 4.0;
                if solid {
                    break;
                }
                let sky = Skin::new(p.frosted, WHITE);
                b.quad(
                    sky,
                    [
                        f.at(u + 1.2, 3.34, front * 0.25),
                        f.at(u, 3.34, front * 0.25),
                        f.at(u, 3.34, front * 0.75),
                        f.at(u + 1.2, 3.34, front * 0.75),
                    ],
                );
            }
            screens(b, p, f, style, posts, both, art(name));
            lights(b, 3.33, 0.2);
        }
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
        "Colorado Station",
        "Dry Creek",
        "Arapahoe",
        "Orchard",
        "Southmoor",
        "Lincoln Station",
        "Louisiana",
        "Fitzsimons",
    ];
    on(&bright).then_some(&ART)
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

/// White letters around the arch at a canopy's end.
fn arched_name(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    name: &str,
    u: f32,
    end: f32,
    [mid, r]: [f32; 2],
) {
    let text = name.to_uppercase();
    let size = 0.26;
    let width = p.text_width(Font::Sans, size, &text);
    let span = PI * 0.62;
    let squeeze = (span * r * 0.92 / width).min(1.0);
    let t = Text::new(Font::Sans, size, WHITE).align(Align::Center);
    let mut pen = -width * squeeze / 2.0;
    for c in text.chars() {
        let w = p.text_width(Font::Sans, size, &c.to_string()) * squeeze;
        // Angle from the top of the arch, clockwise as the viewer sees.
        let a = (pen + w / 2.0) / r;
        pen += w;
        let z = 3.1 + 0.85 * a.cos() + 0.08;
        let across = mid - r * a.sin() * end;
        let o = f.at(u + 0.012 * end, z, across);
        let right = -f.n * end;
        let lean = -a * 0.42;
        let (sin, cos) = lean.sin_cos();
        let g = Frame {
            o,
            r: right * cos + f.up * sin,
            up: f.up * cos - right * sin,
            n: f.r * end,
        };
        p.label_within(b, &g, &c.to_string(), &t, w);
    }
}

/// Black panel across the platform: lines, destinations, and the station.
fn hanging_sign(b: &mut Builder, p: &Palette, f: &Frame, name: &str, calls: &[Call]) {
    // Signs with the whole name have the logo in front.
    let whole = name.ends_with(" Station");
    let (w, end, logo) = if whole {
        (3.2, 0.12, 1.75)
    } else {
        (2.5, 0.32, 0.16)
    };
    let h = 0.5;
    for f in [*f, f.flipped()] {
        let u = w / 2.0;
        b.rect(p.sheeted(rgb(0x9da3a4)), &f, -u, u, 0.0, h, 0.03);
        b.rect(
            p.painted(BLACK),
            &f,
            -u + 0.015,
            u - 0.015,
            0.015,
            h - 0.015,
            0.032,
        );
        let t = Text::new(Font::Sans, 0.15, WHITE).align(Align::Right);
        p.label_within(
            b,
            &f.moved(u - end, 0.18, 0.034),
            &name.to_uppercase(),
            &t,
            if whole { 1.45 } else { 1.08 },
        );
        p.logo(b, &f.moved(u - logo, 0.25, 0.034), Logo::OlderRed, 0.09);
        let mut pen = -u + 0.1;
        for c in calls.iter().take(2) {
            badge(b, p, &f.moved(pen + 0.08, 0.31, 0.034), c, 0.15);
            let t = Text::new(Font::Sans, 0.075, WHITE).align(Align::Left);
            // The badge has the line, e.g., of "C-Line to Mineral".
            let place = stops::title(&c.headsign);
            let place = place
                .strip_prefix(&format!("{}-Line ", c.route))
                .unwrap_or(&place);
            let place = place.strip_prefix("to ").unwrap_or(place);
            p.label_within(b, &f.moved(pen, 0.12, 0.034), place, &t, 0.42);
            pen += 0.52;
        }
    }
    for u in [-w * 0.4, w * 0.4] {
        b.tube(
            p.painted(BLACK),
            f.at(u, h, 0.0),
            f.at(u, h + 0.5, 0.0),
            0.015,
            0.015,
            4,
            false,
        );
    }
}

/// A line's letter on the line's color.
pub(super) fn badge(b: &mut Builder, p: &Palette, f: &Frame, c: &Call, size: f32) {
    let [r, g, k] = c.color;
    let h = size / 2.0;
    b.rect(p.sheeted([r, g, k, 255]), f, -h, h, -h, h, 0.0);
    let [r, g, k] = c.text;
    let t = Text::new(Font::Sans, size * 0.8, [r, g, k, 255]).align(Align::Center);
    p.label_within(
        b,
        &f.moved(0.0, -size * 0.29, 0.002),
        &c.route,
        &t,
        size * 0.85,
    );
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
        p.label_within(b, &f.moved(-u + 0.06, 0.06, 0.104), &line, &t, 1.0);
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

/// Free-standing panel in a sage frame, as RTD's wayfinding signs are.
pub(super) fn pylon(b: &mut Builder, p: &Palette, f: &Frame, title: &str, lines: &[String]) {
    let (w, z0, z1) = (0.95, 0.75, 2.35);
    let u = w / 2.0;
    for x in [-u * 0.6, u * 0.6] {
        let foot = f.at(x, 0.0, 0.0);
        b.tube(
            p.painted(BLACK),
            foot,
            f.at(x, z0, 0.0),
            0.035,
            0.035,
            8,
            false,
        );
        b.tube(
            p.painted(BLACK),
            foot,
            f.at(x, 0.1, 0.0),
            0.12,
            0.11,
            10,
            true,
        );
    }
    b.bar(p.painted(SAGE), f, -u, u, z0, z1, -0.05, 0.05, 0);
    for f in [*f, f.flipped()] {
        let f = f.moved(0.0, 0.0, 0.051);
        b.rect(
            p.painted(BLACK),
            &f,
            -u + 0.05,
            u - 0.05,
            z0 + 0.12,
            z1 - 0.24,
            0.0,
        );
        p.logo(b, &f.moved(u - 0.17, z1 - 0.13, 0.0), Logo::OlderRed, 0.09);
        let t = Text::new(Font::Sans, 0.075, WHITE);
        p.label_within(b, &f.moved(-u + 0.1, z1 - 0.38, 0.002), title, &t, w - 0.2);
        let t = Text::new(Font::Sans, 0.055, WHITE);
        for (i, l) in lines.iter().take(9).enumerate() {
            let v = z1 - 0.52 - i as f32 * 0.095;
            p.label_within(b, &f.moved(-u + 0.1, v, 0.002), l, &t, w - 0.2);
        }
    }
}

fn furnish(s: &mut Site, d: &Deck, style: Style, name: &str, calls: &[Call], commuter: bool) {
    let heading = d.toward.y.atan2(d.toward.x);
    let spine = d.spine();
    let n = ((d.half.x * 2.0 - 6.0) / 17.0).floor().max(1.0) as i32;
    for i in 0..n {
        let along = (i as f32 - (n - 1) as f32 / 2.0) * 17.0 + 8.0;
        let p = d.at(along, spine - if d.both { 0.0 } else { 0.4 });
        if d.holds(p) {
            crate::props::lamp_post(s, post(name, style, calls), p, heading + PI / 2.0);
        }
    }
    let mut lines: Vec<String> = calls
        .iter()
        .take(6)
        .map(|c| format!("{}  {}", c.route, stops::title(&c.headsign)))
        .collect();
    lines.push(
        if commuter {
            "Tickets required"
        } else {
            "Show proof of fare"
        }
        .to_owned(),
    );
    for end in [-1.0f32, 1.0] {
        let p = d.at(end * (d.half.x - 16.0).max(2.0), spine * 0.6);
        if d.holds(p) {
            let f = Frame::facing(s.local(p), heading + PI / 2.0 * end);
            pylon(&mut s.near, &s.lib.palette, &f, name, &lines);
            pylon_far(&mut s.far, &s.lib.palette, &f);
        }
    }
}

/// Lamp of the station's line.
fn post(name: &str, style: Style, calls: &[Call]) -> Item {
    let (color, head) = match style.roof {
        Roof::Arch => (0x1e3a34, PlatformHead::Cone),
        Roof::Hung(_) if name.contains("88th") => (0x23272a, PlatformHead::Boxes),
        Roof::Strip => (0xe8eae8, PlatformHead::Discs),
        Roof::Hung(_) => (0xe8eae8, PlatformHead::Boxes),
        Roof::Flat(_) => (0x6d7376, PlatformHead::Boxes),
        Roof::Gable(_) if name.contains("University of Denver") => (0x7c1f2c, PlatformHead::Boxes),
        Roof::Gable(_) if calls.iter().any(|c| c.route == "W") => (0x23272a, PlatformHead::Bells),
        _ => (0x23272a, PlatformHead::Boxes),
    };
    Item::Platform { color, head }
}

fn pylon_far(b: &mut Builder, p: &Palette, f: &Frame) {
    b.bar(p.painted(BLACK), f, -0.47, 0.47, 0.75, 2.35, -0.05, 0.05, 0);
}

/// Ramps to the first door of a light rail train, at the leading end of each
/// boarding side.
fn blocks(s: &mut Site, d: &Deck, style: Style, _tracks: &[Track]) {
    if d.half.y < 1.4 || d.half.x < 25.0 {
        return;
    }
    let brick = matches!(style.roof, Roof::Arch);
    // Trains keep right, so the leading end is on the left of a rider who
    // faces the track.
    let sides: &[f32] = if d.both { &[1.0, -1.0] } else { &[1.0] };
    for &side in sides {
        let out = d.toward * side;
        // Track 11's stands across the track, under the FreeRide's canopy.
        if matches!(style.roof, Roof::Strip) && out.x > 0.0 {
            continue;
        }
        let lead = -out.perp();
        let sign = lead.dot(d.axis).signum();
        let edge = d.half.y - 0.12;
        let f = {
            let o = d.at(sign * (d.half.x - 3.0), side * edge);
            Frame {
                o: s.local(o),
                r: lead.extend(0.0),
                up: Vec3::Z,
                n: out.extend(0.0),
            }
        };
        high_block(s, &f, brick);
    }
}

/// Ramp up to a car's floor, on a frame which faces the track, with the high
/// end at the origin and the ramp to the left.
pub(super) fn high_block(s: &mut Site, f: &Frame, brick: bool) {
    let wall: Skin = if brick {
        Surface::BrickRed.into()
    } else {
        Surface::ConcreteWall.into()
    };
    // Landing at the car's floor, and a ramp behind.
    let (h, w) = (0.74, 1.5);
    let (landing, ramp) = (1.9, 8.5);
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
                v(-landing - ramp, 0.0, 0.0),
                v(-landing, h, 0.0),
                v(-landing, h, -w),
                v(-landing - ramp, 0.0, -w),
            ],
        );
        // Sides, front, and end.
        for (z, turn) in [(0.0, false), (-w, true)] {
            let q = [
                v(-landing, 0.0, z),
                v(0.0, 0.0, z),
                v(0.0, h, z),
                v(-landing, h, z),
            ];
            quad(b, wall, if turn { [q[1], q[0], q[3], q[2]] } else { q });
            let t = [
                v(-landing - ramp, 0.0, z),
                v(-landing, 0.0, z),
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
    let rail = pal.painted(if brick { DARK_GREEN } else { BLACK });
    for (a, z) in [
        (f.at(0.0, h, -w + 0.06), f.at(-landing, h, -w + 0.06)),
        (
            f.at(-landing, h, -w + 0.06),
            f.at(-landing - ramp, 0.0, -w + 0.06),
        ),
        (
            f.at(-landing - 0.1, h, -0.08),
            f.at(-landing - ramp, 0.0, -0.08),
        ),
        (f.at(-0.05, h, -0.1), f.at(-0.05, h, -w + 0.06)),
    ] {
        railing(&mut s.near, &mut s.far, rail, a, z);
    }
    // Blue wheelchair sign.
    let back = f.at(-landing - 0.2, 0.0, -w - 0.02);
    s.near.tube(
        galvanized(),
        back,
        back + Vec3::Z * 2.6,
        0.022,
        0.022,
        6,
        true,
    );
    let h = f.n.y.atan2(f.n.x) + PI;
    let g = Frame::facing(back + Vec3::Z * 2.15, h).moved(0.0, 0.0, 0.03);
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
