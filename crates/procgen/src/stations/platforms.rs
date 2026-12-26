//! Rail platforms: the body, the yellow strip, canopies, high-block ramps,
//! and signs, in the style of the line.

use std::f32::consts::PI;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::network::Mode;
use rtd_core::world::{AreaKind, PropKind, RailKind};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::surface::{TileSurface, platform as shared};

use super::high_block::{Fold, HighBlock, LANE, RISE, Standing};
use super::{Call, Canopy, Service, Stop, freeride, landing_roof, short_name, stops, union};
use crate::kit::{
    Builder, Color, Frame, Skin, WHITE, bounding_box, contains, edge_distance, polygon, rgb, ring,
    skip,
};
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use crate::passage::Passage;
use crate::props::{Item, PlatformHead, Ramp, Site, galvanized};
use crate::streets::{Streets, Track};

const YELLOW: Color = rgb(0xffd25a);
const BLACK: Color = rgb(0x1c1e20);
const DARK_GREEN: Color = rgb(0x1e3a34);
const SAGE: Color = rgb(0xb4c6bd);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Roof {
    /// Corrugated barrel vault under a red arch with the station's name.
    Arch,
    /// A tall vault across two low ones, each under an arch with the name:
    /// the stations of the downtown loop and Welton Street.
    Crossed,
    /// Dark grid ceiling on round columns, under the Convention Center.
    Grid,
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
    if on(&["Florida", "Iliff", "2nd", "13th", "Fitzsimons", "Aurora"]) {
        return s(rgb(0x2b2422), Roof::Vault(rgb(0x9c4a3c)));
    }
    if on(&["Colfax Station"]) {
        return s(rgb(0x2b2422), Roof::Vault(rgb(0xdfe2e1)));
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
    } = plan;
    let rail = if commuter && !matches!(style.roof, Roof::Flat(_)) {
        BLACK
    } else {
        style.frame
    };
    guard(s, &deck, &edges, joint.as_ref(), rail);
    let measured = measured.map(|list| {
        let spine = joint.map_or(0.0, |q| {
            let out = |p: Vec2| (p - deck.center).dot(deck.toward);
            let [a, b] = [out(q[0]), out(q[2])];
            if a.abs() > b.abs() { a } else { b }
        });
        let large = |(w, c): (Way, Canopy)| Large::new(&w, c, &name, spine);
        list.into_iter().map(large).collect::<Vec<_>>()
    });
    if let Some(list) = &measured {
        for c in list {
            large_canopy(s, &deck, c, style, &name, &calls);
        }
    } else {
        canopies(s, &deck, style, &name, &calls);
    }
    let large = measured.unwrap_or_default();
    furnish(s, &deck, &large, style, &name, &calls, commuter);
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
    canopies: Option<Vec<(Way, Canopy)>>,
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
    let measured: Vec<(Way, &Stop)> = (near.iter())
        .filter_map(|s| {
            let way = Way::measured(s, outline, (center, axis, half), toward, both, edges)?;
            Some((way, *s))
        })
        .collect();
    let list = |s: &Stop| s.block.as_ref()?.canopies.clone();
    let canopies = (!commuter && near.iter().any(|s| list(s).is_some())).then(|| {
        (measured.iter())
            .flat_map(|(w, s)| list(s).into_iter().flatten().map(|c| (*w, c)))
            .collect()
    });
    let measured: Vec<Way> = measured.into_iter().map(|m| m.0).collect();
    let ways = if !measured.is_empty() {
        measured
    } else if matches!(style.roof, Roof::Crossed | Roof::Grid) {
        // The far platform's stop is nearer to that platform's track, and the
        // feed's records of whole stations give no true direction.
        let here = |t: &&Stop| {
            let off = (t.pos.truncate() - center).dot(toward);
            !t.routes.is_empty() && (both || (-half.y..half.y + 3.0).contains(&off))
        };
        let close: Vec<&Stop> = near.iter().copied().filter(here).collect();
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
    };
    Some(Plan {
        deck,
        style,
        name,
        calls,
        commuter,
        canopies,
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
    /// Ways in which trains leave, where the place of the ramp is known.
    ways: Vec<Way>,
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
        /// Length of the landing, and how far the front stops past it.
        const LANDING: f32 = 3.2;
        const PAST: f32 = 0.5;
        let block = s.block.as_ref()?;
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
        let edge = edges.iter().find_map(|e| {
            let (a, b) = (along(e.a), along(e.b));
            let t = (along(door) - a) / (b - a);
            let out = (e.a.lerp(e.b, t) - center).dot(toward) * side;
            ((0.0..=1.0).contains(&t) && out > 0.0).then_some(out)
        });
        let end = travel.dot(axis).signum();
        Some(Self {
            end,
            side,
            edge: edge.unwrap_or(half.y),
            north: travel.y > 0.0,
            mark: along(s.pos.truncate()) * end,
            roofs: [None; 2],
            ramp: Approach {
                ahead: !block.behind,
                from: if block.behind { PAST } else { LANDING + PAST },
                landing: LANDING,
                ramp: block.ramp,
                fold: block.turns,
                roof: block.roof,
            },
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
    /// Moves a place `along` the platform out of a ramp in the way: past the
    /// ramp, or back beside the train.
    fn clear(&self, along: f32, past: bool) -> f32 {
        // Roofs reach past the landing.
        let margin = |w: &Way| if w.ramp.roof { 2.6 } else { 0.4 };
        let within = |w: &&Way| {
            let [back, front] = w.ramp.span();
            let margin = margin(w);
            let narrow = w.edge - w.ramp.width() < self.spine() + 0.4;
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

    /// The part of the platform where canopies may stand: between the ramps.
    fn free(&self) -> [f32; 2] {
        /// Meters kept clear at an end.
        const END: f32 = 12.0;
        let mut out = [END - self.half.x, self.half.x - END];
        for w in &self.ways {
            let limit = w.mark + w.ramp.span()[0] - 1.0;
            if w.end > 0.0 {
                out[1] = out[1].min(limit);
            } else {
                out[0] = out[0].max(-limit);
            }
        }
        out
    }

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
fn guard(s: &mut Site, d: &Deck, boarding: &[Edge], joint: Option<&[Vec2; 4]>, color: Color) {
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
    if style.roof == Roof::Grid {
        grid(s, d, name, calls);
        return;
    }
    let spine = d.spine();
    let [first, last] = d.free();
    let usable = last - first;
    let count = ((usable / 26.0).floor() as i32).clamp(1, 4);
    let spread = |i: i32| {
        let along = (i as f32 - (count - 1) as f32 / 2.0) * (usable / count as f32).min(34.0);
        ((first + last) / 2.0 + along, None)
    };
    let downtown = |w: &Way| {
        let w = *w;
        let place = move |(behind, v)| (w.end * (w.mark - behind), Some((w, v)));
        w.roofs.into_iter().flatten().map(place)
    };
    let places: Vec<(f32, Option<(Way, Vaults)>)> = if style.roof == Roof::Crossed {
        d.ways.iter().flat_map(downtown).collect()
    } else {
        (0..count).map(spread).collect()
    };
    for (along, way) in places {
        let mid = d.at(along, spine);
        if !d.holds(d.at(along, 0.0)) || !d.holds(mid) {
            continue;
        }
        let heading = d.toward.y.atan2(d.toward.x);
        let f = Frame::facing(s.local(mid), heading);
        let pal = &s.lib.palette;
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            if let Some((w, v)) = way {
                crossed(b, pal, &f, reach(d.both), v, name, fine);
                direction(b, pal, &f, v.half, [w.north; 2]);
            } else {
                canopy(b, pal, &f, style, d.both, name, fine);
            }
        }
        if way.is_some_and(|(_, v)| v.half < 4.0) {
            continue;
        }
        // Station name and next trains, under the roof.
        let z = match style.roof {
            Roof::Arch => 2.75,
            Roof::Crossed => 2.25,
            _ => 2.6,
        };
        let sign = f.moved(0.0, z, if d.both { 0.0 } else { 0.9 });
        let sign = if way.is_some() {
            sign
        } else {
            sign.turned(PI / 2.0)
        };
        hanging_sign(&mut s.near, pal, &sign, name, calls);
        seats(s, &f, heading, d.both, calls);
        // Behind the shelter's posts, away from the ramp.
        let rear = way.map_or(1.0, |(w, _)| -w.end * f.r.truncate().dot(d.axis).signum());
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

/// A canopy measured in aerial photos.
struct Large {
    cover: landing_roof::Cover,
    /// Middle on the platform, along the axis and toward the track.
    middle: Vec2,
    half: Vec2,
    /// Side of the platform with the track: 1 toward the track, or -1.
    side: f32,
    north: bool,
    /// Trains stop on both sides.
    island: bool,
    /// A vault which turns across the platform.
    across: bool,
}

impl Large {
    fn new(w: &Way, c: Canopy, name: &str, spine: f32) -> Self {
        let [from, to] = c.along;
        let long = to - from;
        let mut cover = landing_roof::large(name, c.across.unwrap_or(long));
        let mut wide = cover.width();
        if let Some(reach) = c.across {
            cover = cover.raised(0.45);
            wide = reach;
        }
        let out = (c.out).map_or(spine, |out| w.side * (w.edge - out - wide / 2.0));
        Self {
            cover,
            middle: Vec2::new(w.end * (w.mark - (from + to) / 2.0), out),
            half: Vec2::new(long, wide) / 2.0,
            side: w.side,
            north: w.north,
            island: c.out.is_none(),
            across: c.across.is_some(),
        }
    }

    /// Whether the canopy reaches over a place on the platform.
    fn covers(&self, along: f32, out: f32) -> bool {
        let d = (Vec2::new(along, out) - self.middle).abs();
        d.x < self.half.x + 0.4 && d.y < self.half.y + 0.4
    }
}

fn large_canopy(s: &mut Site, d: &Deck, c: &Large, style: Style, name: &str, calls: &[Call]) {
    /// Longest canopy with one group of seats.
    const GROUP: f32 = 25.0;
    let toward = d.toward * c.side;
    let heading = toward.y.atan2(toward.x);
    let f = Frame::facing(s.local(d.at(c.middle.x, c.middle.y)), heading);
    let pal = &s.lib.palette;
    let over = if c.across { f.turned(PI / 2.0) } else { f };
    let line = f.moved(0.0, 0.0, c.cover.posts());
    let long = 2.0 * c.half.x;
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
        let sign = g.moved(0.0, 2.6, if c.island { 0.0 } else { 0.9 });
        let sign = sign.turned(PI / 2.0);
        hanging_sign(&mut s.near, &s.lib.palette, &sign, name, calls);
        seats(s, g, heading, c.island, calls);
        let can = g.at(4.6, 0.0, 0.2) + s.origin.as_vec3();
        s.add(Item::TrashCan, can, heading);
    }
}

/// Name signs at both ends of a large canopy, on a frame at the middle.
fn crests(b: &mut Builder, p: &Palette, f: &Frame, c: &Large, name: &str, fine: bool) {
    use landing_roof::Crest;
    let long = c.half.x;
    let half = c.cover.width() / 2.0;
    let (arc, inset, text) = match c.cover.crest {
        Crest::None => return,
        Crest::Vault => {
            let arc = Arc {
                half,
                foot: c.cover.eave,
                rise: 0.6,
            };
            // Each end of an island tells the direction which leads out there.
            let north = [1.0f32, -1.0].map(|e| if c.island { f.r.y * e > 0.0 } else { c.north });
            direction(b, p, &f.moved(0.0, 0.7, -0.6), long, north);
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

/// How far a roof reaches from the posts toward the track and away.
fn reach(both: bool) -> [f32; 2] {
    if both { [2.6, 2.6] } else { [3.2, 0.7] }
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
    let [front, back] = reach(both);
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
        Roof::Strip | Roof::Flat(_) | Roof::Grid | Roof::Crossed => {}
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
        p.logo(b, &upright(a * reach, tall / 2.0 + 0.01), Logo::White, 0.2);
    }
    let text = name.to_uppercase();
    let size = 0.25;
    let width = p.text_width(Font::Sans, size, &text);
    let r = arc.radius() + 0.1;
    let squeeze = (reach * r * 1.32 / width).min(1.0);
    let t = Text::new(Font::Sans, size, rgb(0xc4283a)).align(Align::Center);
    let mut pen = -width * squeeze / 2.0;
    for c in text.chars() {
        let w = p.text_width(Font::Sans, size, &c.to_string()) * squeeze;
        let g = upright((pen + w / 2.0) / r, 0.13);
        pen += w;
        p.label_within(b, &g, &c.to_string(), &t, w);
    }
}

/// Bands under both ends of a shelter, which tell the direction of the trains:
/// first at the end to the frame's right.
fn direction(b: &mut Builder, p: &Palette, f: &Frame, half: f32, north: [bool; 2]) {
    for (e, north) in [1.0f32, -1.0].into_iter().zip(north) {
        let (color, text) = if north {
            (rgb(0x0f8f6c), "Northbound")
        } else {
            (rgb(0x1f5fb0), "Southbound")
        };
        let g = Frame {
            o: f.at((half - 0.15) * e, 2.62, 0.6),
            r: -f.n * e,
            up: f.up,
            n: f.r * e,
        };
        b.bar(p.painted(color), &g, -1.5, 1.5, 0.0, 0.3, -0.04, 0.04, 0);
        let t = Text::new(Font::Sans, 0.17, WHITE).align(Align::Left);
        for g in [g, g.flipped()] {
            p.label_within(b, &g.moved(-1.35, 0.08, 0.044), text, &t, 1.2);
        }
    }
}

/// Ceiling of a dark grid in white frames on round columns, under the
/// Convention Center.
fn grid(s: &mut Site, d: &Deck, name: &str, calls: &[Call]) {
    let heading = d.toward.y.atan2(d.toward.x);
    let spine = if d.both { 0.0 } else { d.spine() * 0.4 };
    let bays = ((d.half.x * 2.0 / 14.0).floor() as i32).max(2);
    let step = d.half.x * 2.0 / bays as f32;
    for i in 0..bays {
        let along = (i as f32 + 0.5) * step - d.half.x;
        let mid = d.at(along, spine);
        if !d.holds(mid) {
            continue;
        }
        let f = Frame::facing(s.local(mid), heading);
        let pal = &s.lib.palette;
        let white = pal.painted(rgb(0xcfd1cc));
        let dark = pal.painted(rgb(0x4b4338));
        let deep = (d.half.y - 0.3).clamp(1.2, 2.6);
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            b.tube(
                Surface::ConcreteWall,
                f.at(0.0, 0.0, 0.0),
                f.at(0.0, 5.6, 0.0),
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
            let sign = f.moved(2.2, 2.6, 0.0).turned(PI / 2.0);
            hanging_sign(&mut s.near, pal, &sign, name, calls);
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
        let t = Text::new(Font::Sans, 0.075, WHITE).align(Align::Left);
        p.label_within(b, &f.moved(-u + 0.1, z1 - 0.38, 0.002), title, &t, w - 0.2);
        let t = Text::new(Font::Sans, 0.055, WHITE).align(Align::Left);
        for (i, l) in lines.iter().take(9).enumerate() {
            let v = z1 - 0.52 - i as f32 * 0.095;
            p.label_within(b, &f.moved(-u + 0.1, v, 0.002), l, &t, w - 0.2);
        }
    }
}

fn furnish(
    s: &mut Site,
    d: &Deck,
    large: &[Large],
    style: Style,
    name: &str,
    calls: &[Call],
    commuter: bool,
) {
    let heading = d.toward.y.atan2(d.toward.x);
    let spine = d.spine();
    let n = ((d.half.x * 2.0 - 6.0) / 17.0).floor().max(1.0) as i32;
    for i in 0..n {
        let along = (i as f32 - (n - 1) as f32 / 2.0) * 17.0 + 8.0;
        let along = d.clear(along, true);
        let out = spine - if d.both { 0.0 } else { 0.4 };
        let p = d.at(along, out);
        if d.holds(p) && !large.iter().any(|c| c.covers(along, out)) {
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
        let along = d.clear(end * (d.half.x - 16.0).max(2.0), false);
        let p = d.at(along, spine * 0.6);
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
        Roof::Arch | Roof::Crossed => (0x1e3a34, PlatformHead::Cone),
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
    let known = !matches!(style.roof, Roof::Crossed | Roof::Grid | Roof::Strip);
    if !known && (d.half.y < 1.4 || d.half.x < 25.0) {
        return Vec::new();
    }
    let brick = matches!(style.roof, Roof::Arch);
    let block = HighBlock {
        brick,
        green: brick || style.roof == Roof::Crossed,
        ..Default::default()
    };
    // The side, the meters to the edge, which way the ramp leads up along the
    // platform, and where the landing ends.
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
            w.edge,
            sign * w.end,
            w.end * (w.mark - r.from),
            block,
        )
    };
    let ends: Vec<(f32, f32, f32, f32, HighBlock)> = if style.roof == Roof::Strip {
        // Trains keep right, so the leading end is on the left of a rider who
        // faces the track.
        let sides: &[f32] = if d.both { &[1.0, -1.0] } else { &[1.0] };
        let end = |&side: &f32| {
            let sign = (-(d.toward * side).perp()).dot(d.axis).signum();
            (side, d.half.y, sign, sign * (d.half.x - 3.0), block)
        };
        sides.iter().map(end).collect()
    } else {
        d.ways.iter().map(at).collect()
    };
    let place = |(side, edge, sign, start, block): (f32, f32, f32, f32, HighBlock)| {
        let out = d.toward * side;
        // Track 11's stands across the track, under the FreeRide's canopy.
        if matches!(style.roof, Roof::Strip) && out.x > 0.0 {
            return None;
        }
        let edge = edge - 0.12;
        let foot = d.at(
            start - sign * (block.landing + block.ramp),
            side * (edge - HighBlock::WIDTH / 2.0),
        );
        let at = foot.truncate().as_dvec2();
        let level = d.shared.height(at);
        let low = match surface.below_decks(at, level, 2.5) {
            Some(g) if !d.holds(foot) => (g.z - level).clamp(-0.5, 0.0) as f32,
            _ => 0.0,
        };
        Some(Standing {
            corner: d.at(start, side * edge),
            lead: d.axis * sign,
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
        green,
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
    let rail = if green { DARK_GREEN } else { BLACK };
    for path in block.rails() {
        let path: Vec<Vec3> = path.into_iter().map(|(t, z, d)| f.at(-t, z, d)).collect();
        bent_railing(&mut s.near, &mut s.far, pal, rail, &path);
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
