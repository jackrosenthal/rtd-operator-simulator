//! Known buildings, drawn from the descriptions of their street fronts in
//! `assets/facades`.
//!
//! A front stands on a line in the plan, seen from the street: `u` runs right
//! from the left end, `v` runs up from the base of the map's building.  The
//! map supplies the footprints, and the rows of openings and the trim here
//! replace the walls which lie along the fronts.

use std::sync::LazyLock;

use glam::{Vec2, Vec3};
use rtd_core::world::{Building, Prop, PropKind, Roof};
use rtd_render::{MaterialId, Surface};
use serde::Deserialize;

mod gambrel;
mod recess;
mod shape;
mod shed;
mod steel;
mod turret;

use self::gambrel::Gambrel;
use self::recess::{Access, Inlay, Recess};
use self::shape::Shape;
use self::shed::{Lantern, Shed};
use self::steel::{Block, Canopy, Flag, Fold, Gable, Grille, Hip, Rail, Ribbon, Rod};
use self::turret::Turret;
use super::Ctx;
use super::commercial;
use super::lot::{Lot, Wall};
use crate::facades::{self, Curtain, Detail, Grid, Window};
use crate::kit::{Builder, Color, Frame, Skin, contains, polygon, rgb, ring, skip};
use crate::letters;
use crate::palette::{Font, Glass, Ink, Lamp, Palette, Text};

static KNOWN: LazyLock<Vec<Known>> = LazyLock::new(|| {
    let files: Vec<File> = rtd_core::assets::load_all("facades/").expect("bundled facades parse");
    files.into_iter().flat_map(|f| f.building).collect()
});

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    building: Vec<Known>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct Known {
    name: String,
    address: String,
    /// What the shapes rest on, and what is a guess.
    evidence: String,
    sources: Vec<String>,
    /// Walls away from the street.
    side: Finish,
    coping: Finish,
    #[serde(default)]
    front: Vec<Front>,
    part: Vec<Part>,
    /// The only trees before the fronts, where the map has too many.
    trees: Option<Vec<[f32; 2]>>,
    /// Meters from a street through the building to the walls and the ceiling.
    passage: Option<[f32; 2]>,
}

/// One of the map's footprints, or a piece of one.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// A point inside the footprint, in meters from Union Station.
    at: [f32; 2],
    /// Counterclockwise outline which replaces the footprint.  Several parts
    /// with outlines split the footprint which holds their points.
    outline: Option<Vec<[f32; 2]>>,
    /// Bottom of the walls above the base, e.g., of a bridge.
    #[serde(default)]
    from: f32,
    /// Top of the walls above the base, where the survey is wrong.
    height: Option<f32>,
    #[serde(default = "parapet")]
    parapet: f32,
    /// Draws the building's fronts, from this footprint's base.
    #[serde(default)]
    fronts: bool,
    side: Option<Finish>,
    /// Covers the roof without a parapet, e.g., for a canopy or a deck.
    top: Option<Finish>,
    /// Of the roof behind the parapet.
    deck: Option<Finish>,
    /// Whether walls away from the street have no windows.
    #[serde(default)]
    blind: bool,
    /// Whether the roof has no machines but the ones which the fronts list.
    #[serde(default)]
    bare: bool,
}

fn parapet() -> f32 {
    0.9
}

/// Materials of the palette which finishes name, and the average color of each.
type Named = (&'static str, fn(&Palette) -> MaterialId, u32);
const NAMED: [Named; 3] = [
    ("Paint", |p| p.paint, 0xffffff),
    ("Matte", |p| p.matte, 0xffffff),
    ("Sandstone", |p| p.sandstone, crate::sandstone::AVERAGE),
];

/// A surface and the color which the wall should have, e.g.,
/// `"BrickTan a84a34"`.  `Paint` and `Matte` have no texture.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Finish {
    coat: Coat,
    tint: Color,
}

#[derive(Clone, Copy, Debug)]
enum Coat {
    Surface(Surface),
    Named(fn(&Palette) -> MaterialId),
}

impl TryFrom<String> for Finish {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        let (name, color) = split(&s)?;
        let named = NAMED.iter().find(|n| n.0 == name);
        let named = named.map(|n| (Coat::Named(n.1), n.2));
        let surface = || Surface::ALL.iter().copied().find(|s| s.name() == name);
        let (coat, average) = named
            .or_else(|| surface().map(|s| (Coat::Surface(s), s.average())))
            .ok_or(format!("no surface {name}"))?;
        Ok(Self {
            coat,
            tint: tint(color, average),
        })
    }
}

/// Name and color of a finish.
pub(crate) fn split(finish: &str) -> Result<(&str, Color), String> {
    let (name, color) = finish
        .split_once(' ')
        .ok_or("expected a surface and a color")?;
    let Tone(color) = color.to_owned().try_into()?;
    Ok((name, color))
}

/// Tint which gives a texture the color.  Tints only darken.
pub(crate) fn tint(color: Color, average: u32) -> Color {
    let base = rgb(average);
    let tint = |i: usize| (u32::from(color[i]) * 255 / u32::from(base[i])).min(255) as u8;
    [tint(0), tint(1), tint(2), 255]
}

impl Finish {
    pub(crate) fn skin(self, p: &Palette) -> Skin {
        let mat = match self.coat {
            Coat::Surface(s) => s.into(),
            Coat::Named(of) => of(p),
        };
        Skin::new(mat, self.tint)
    }
}

/// sRGB as six hexadecimal digits.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Tone(pub(crate) Color);

impl TryFrom<String> for Tone {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        let color = u32::from_str_radix(&s, 16).map_err(|e| format!("{s}: {e}"))?;
        Ok(Self(rgb(color)))
    }
}

fn dark() -> Tone {
    Tone(rgb(0x26292b))
}

/// Positions along a front.  Negative ones count from the right end.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Along {
    List(Vec<f32>),
    /// Groups of `each` positions `step` apart, around the given centers.
    Groups {
        centers: Vec<f32>,
        each: u32,
        step: f32,
    },
    /// `n` even bays between the insets, with a group in each.
    Even {
        n: u32,
        #[serde(default)]
        inset: [f32; 2],
        #[serde(default = "one")]
        each: u32,
        #[serde(default)]
        step: f32,
    },
}

fn one() -> u32 {
    1
}

impl Along {
    fn centers(&self, len: f32) -> Vec<f32> {
        let from_end = |u: &f32| if *u < 0.0 { len + u } else { *u };
        let (centers, each, step) = match self {
            Along::List(l) => (l.iter().map(from_end).collect(), 1, 0.0),
            Along::Groups {
                centers,
                each,
                step,
            } => (centers.iter().map(from_end).collect(), *each, *step),
            Along::Even {
                n,
                inset,
                each,
                step,
            } => {
                let bay = (len - inset[0] - inset[1]) / *n as f32;
                let at = |i: u32| inset[0] + (i as f32 + 0.5) * bay;
                ((0..*n).map(at).collect::<Vec<_>>(), *each, *step)
            }
        };
        let offset = |k: u32| (k as f32 - (each as f32 - 1.0) / 2.0) * step;
        let group = |c: f32| (0..each).map(move |k| c + offset(k));
        centers.into_iter().flat_map(group).collect()
    }
}

/// Part of a front's width; ends at or below 0 count from the right end.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(transparent)]
struct Span([f32; 2]);

impl Span {
    fn on(self, len: f32) -> [f32; 2] {
        let [a, z] = self.0;
        [
            if a < 0.0 { len + a } else { a },
            if z <= 0.0 { len + z } else { z },
        ]
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Front {
    /// Left and right ends in meters from Union Station.  Fronts with the same
    /// design share an entry.
    lines: Vec<[[f32; 2]; 2]>,
    v: [f32; 2],
    /// Surfaces from the bottom up, each to a height.
    walls: Vec<(f32, Finish)>,
    /// Outline of the wall above `v[1]`, e.g., a gable.
    #[serde(default)]
    crest: Vec<[f32; 2]>,
    coping: Option<Finish>,
    #[serde(default)]
    rows: Vec<Row>,
    #[serde(default)]
    bands: Vec<Band>,
    #[serde(default)]
    teeth: Vec<Teeth>,
    #[serde(default)]
    piers: Vec<Pier>,
    #[serde(default)]
    panels: Vec<Panel>,
    #[serde(default)]
    boards: Vec<Boards>,
    #[serde(default)]
    curtains: Vec<Glazing>,
    #[serde(default)]
    awnings: Vec<Awning>,
    #[serde(default)]
    signs: Vec<Sign>,
    #[serde(default)]
    lamps: Vec<Lamps>,
    #[serde(default)]
    patios: Vec<Patio>,
    #[serde(default)]
    gates: Vec<Gate>,
    #[serde(default)]
    recesses: Vec<Recess>,
    #[serde(default)]
    access: Vec<Access>,
    #[serde(default)]
    inlays: Vec<Inlay>,
    #[serde(default)]
    ribbons: Vec<Ribbon>,
    #[serde(default)]
    folds: Vec<Fold>,
    #[serde(default)]
    rods: Vec<Rod>,
    #[serde(default)]
    blocks: Vec<Block>,
    #[serde(default)]
    grilles: Vec<Grille>,
    #[serde(default)]
    canopies: Vec<Canopy>,
    #[serde(default)]
    rails: Vec<Rail>,
    #[serde(default)]
    flags: Vec<Flag>,
    #[serde(default)]
    hips: Vec<Hip>,
    #[serde(default)]
    gambrels: Vec<Gambrel>,
    #[serde(default)]
    gables: Vec<Gable>,
    #[serde(default)]
    shapes: Vec<Shape>,
    #[serde(default)]
    sheds: Vec<Shed>,
    #[serde(default)]
    lanterns: Vec<Lantern>,
    #[serde(default)]
    turrets: Vec<Turret>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    #[default]
    Window,
    Door,
    /// Open to the dark, e.g., a parking deck.
    Void,
    /// Only the hood, on a solid wall.
    Blind,
}

/// Openings with their bottom at `v`, `w` wide, and `h` high to the crown.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    at: Along,
    v: f32,
    w: f32,
    h: f32,
    /// Height of the arch above the springing; more than half of the width
    /// makes a half circle.
    #[serde(default)]
    rise: f32,
    #[serde(default)]
    kind: Kind,
    #[serde(default = "home")]
    glass: Glass,
    #[serde(default = "dark")]
    frame: Tone,
    #[serde(default = "sash")]
    lights: [u8; 2],
    #[serde(default = "recess")]
    recess: f32,
    sill: Option<Finish>,
    hood: Option<Hood>,
}

fn home() -> Glass {
    Glass::Home
}

fn sash() -> [u8; 2] {
    [1, 2]
}

fn recess() -> f32 {
    0.2
}

/// Ring of brick or stone around an arch, or the lintel of a square opening.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hood {
    finish: Finish,
    thick: f32,
    #[serde(default = "proud")]
    out: f32,
    /// Height of a keystone above the crown.
    #[serde(default)]
    key: f32,
}

fn proud() -> f32 {
    0.04
}

/// Molding: steps of height and depth, from `v` up.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Band {
    v: f32,
    steps: Vec<(f32, f32)>,
    finish: Finish,
    #[serde(default)]
    u: Span,
}

/// Row of small blocks: dentils, corbels, or brackets.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Teeth {
    v: f32,
    /// Width, height, and depth.
    size: [f32; 3],
    step: f32,
    finish: Finish,
    #[serde(default)]
    u: Span,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pier {
    at: Along,
    w: f32,
    v: [f32; 2],
    out: f32,
    finish: Finish,
    /// Height of a wider stone on top.
    #[serde(default)]
    cap: f32,
}

/// Flat field on the wall, or above it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    #[serde(default)]
    u: Span,
    v: [f32; 2],
    #[serde(default = "proud")]
    out: f32,
    finish: Finish,
    /// Columns and rows of dark holes in pierced brick.
    #[serde(default)]
    holes: [u32; 2],
}

/// Rain screen of level boards, or courses of long bricks, in mixed colors with
/// gaps between.  Around openings and piers, the wall shows in the gaps.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Boards {
    #[serde(default)]
    u: Span,
    v: [f32; 2],
    /// Height of a board with the gap.
    board: f32,
    /// Length of a board with the joint.
    bay: f32,
    /// Whether joints are thin, and every second course starts with half a
    /// board, like bricks.
    #[serde(default)]
    bond: bool,
    gap: Tone,
    colors: Vec<Tone>,
}

/// Glass wall between metal bars, `out` from the front.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Glazing {
    #[serde(default)]
    u: Span,
    v: [f32; 2],
    #[serde(default)]
    out: f32,
    glass: Glass,
    bar: Tone,
    bay: f32,
    story: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Awning {
    at: Along,
    w: f32,
    v: [f32; 2],
    out: f32,
    cloth: Tone,
    #[serde(default)]
    text: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sign {
    text: String,
    at: Along,
    /// Baseline.
    v: f32,
    h: f32,
    #[serde(default)]
    out: f32,
    font: Font,
    color: Tone,
    #[serde(default)]
    lit: bool,
    /// Color of a board which stands out from the wall, with the text on both
    /// sides, one letter below the other.
    blade: Option<Tone>,
    /// Color of the edges of solid letters.
    solid: Option<Tone>,
}

/// Gooseneck lamps which shine down the wall.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lamps {
    at: Along,
    v: f32,
    #[serde(default = "arm")]
    out: f32,
    color: Tone,
    #[serde(default = "glow")]
    candela: f32,
}

fn arm() -> f32 {
    0.7
}

fn glow() -> f32 {
    160.0
}

/// Platform with a railing along the sidewalk.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Patio {
    #[serde(default)]
    u: Span,
    out: f32,
    h: f32,
    rail: Tone,
}

/// Arch of bulb letters over the sidewalk.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Gate {
    at: Along,
    w: f32,
    h: f32,
    out: f32,
    text: String,
    color: Tone,
}

fn parts(b: &Building) -> impl Iterator<Item = (&'static Known, &'static Part)> {
    let outer = ring(&b.footprint.outer);
    let parts = KNOWN
        .iter()
        .flat_map(|k| k.part.iter().map(move |p| (k, p)));
    parts.filter(move |(_, p)| {
        let at = Vec2::from(p.at);
        let near = outer.first().is_some_and(|q| at.distance(*q) < 150.0);
        near && contains(&outer, at)
    })
}

fn find(b: &Building) -> Option<(&'static Known, &'static Part)> {
    // One part of a building which the list splits lies inside another, e.g.,
    // a post below a canopy.
    let same = |p: &Part| {
        let first = p.outline.as_ref().and_then(|o| o.first());
        first == b.footprint.outer.first() && p.from == b.min_height
    };
    parts(b).find(|(_, p)| same(p)).or_else(|| parts(b).next())
}

pub fn covers(b: &Building) -> bool {
    find(b).is_some()
}

/// The building with corrections from photos, in one or more parts, or nothing
/// where the map is right.
pub fn corrected(b: &Building) -> Vec<Building> {
    let parts: Vec<&Part> = parts(b).map(|p| p.1).collect();
    let split = parts.iter().any(|p| p.outline.is_some());
    let used = parts.into_iter().enumerate();
    used.filter(|(i, p)| if split { p.outline.is_some() } else { *i == 0 })
        .map(|(_, part)| {
            let mut b = b.clone();
            if let Some(o) = &part.outline {
                b.footprint = polygon(&ring(o));
                b.min_height = part.from;
            }
            b.height = part.height.unwrap_or(b.height);
            b.roof = Roof::Flat;
            b.color = None;
            b
        })
        .collect()
}

/// Room beside and above a street through the building, where photos show it.
pub fn passage(b: &Building) -> Option<[f32; 2]> {
    find(b)?.0.passage
}

/// Whether the map has a tree before a known front where none grows.
pub(crate) fn fells(p: &Prop) -> bool {
    if !matches!(p.kind, PropKind::Tree { .. }) {
        return false;
    }
    let at = Vec2::new(p.pos[0], p.pos[1]);
    let bare = KNOWN
        .iter()
        .filter_map(|k| Some((k, k.trees.as_ref()?)))
        .filter(|(_, trees)| !trees.iter().any(|t| at.distance(Vec2::from(*t)) < 4.0));
    bare.flat_map(|(k, _)| &k.front)
        .flat_map(|f| &f.lines)
        .any(|line| {
            let [a, z] = line.map(Vec2::from);
            let r = (z - a).normalize();
            let (u, d) = ((at - a).dot(r), -r.perp_dot(at - a));
            (-1.0..a.distance(z) + 1.0).contains(&u) && (0.0..10.0).contains(&d)
        })
}

/// Draws a building of the catalog; false for others.
pub fn draw(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) -> bool {
    let Some((known, part)) = find(l.src) else {
        return false;
    };
    let side = part.side.unwrap_or(known.side).skin(c.palette);
    for w in &l.walls {
        if known.fronted(c, w) {
            continue;
        }
        plain(c, b, l, w, side, part.blind, w.detail(d));
    }
    if l.src.min_height > 0.5 {
        b.floor(side, &l.poly, l.base + l.src.min_height, false);
    }
    let coping = known.coping.skin(c.palette);
    match part.top {
        Some(top) => b.floor(top.skin(c.palette), &l.poly, l.base + l.height, true),
        None => {
            let deck = part.deck.map(|k| k.skin(c.palette));
            commercial::roof(c, b, l, [side, coping], deck, part.parapet, part.bare, d);
        }
    }
    if part.fronts {
        for f in &known.front {
            for line in &f.lines {
                let [a, z] = line.map(|p| c.local(Vec2::from(p)).extend(l.base));
                let w = Elevation {
                    c,
                    f: Frame::wall(a, z),
                    len: a.distance(z),
                    s: f,
                    d,
                };
                w.draw(b);
            }
        }
    }
    true
}

/// Alley wall: plain brick, with a few windows where someone may look.
fn plain(c: &Ctx, b: &mut Builder, l: &Lot, w: &Wall, s: Skin, blind: bool, d: Detail) {
    let h = l.height;
    let from = l.src.min_height.max((w.party - 0.5).max(0.0));
    if from >= h {
        return;
    }
    if from == 0.0 && w.low < 0.0 {
        b.rect(s.shaded(0.62), &w.f, 0.0, w.len, w.low - 0.3, 0.0, 0.0);
    }
    if blind || w.party > 2.0 || w.len < 6.0 || h - from < 6.0 {
        b.rect(s, &w.f, 0.0, w.len, from, h, 0.0);
        return;
    }
    let floors = ((h - 1.4) / 3.9).floor();
    let g = Grid {
        bay: 3.7,
        pier: 2.6,
        corner: 1.2,
        window: 1.9,
        spandrel_in: 0.01,
        ..Grid::new(s, 3.7, (h - 1.4) / floors)
    };
    let span = [0.0, w.len];
    facades::grid(b, c.palette, &w.f, span, [from, h], floors as u32, &g, d);
}

impl Known {
    /// Whether the fronts cover more than half of a wall of the map.
    fn fronted(&self, c: &Ctx, w: &Wall) -> bool {
        let lines = self.front.iter().flat_map(|f| &f.lines);
        let mut shared: Vec<[f32; 2]> = lines
            .filter_map(|line| {
                let [a, z] = line.map(|p| c.local(Vec2::from(p)));
                let r = (z - a).normalize();
                let start = w.f.o.truncate() - a;
                let end = start + w.f.r.truncate() * w.len;
                let off = |p: Vec2| p.perp_dot(r).abs();
                let (u0, u1) = (start.dot(r), end.dot(r));
                // The front turns the same way as the wall when both run right.
                let along = u1 > u0 && off(start).max(off(end)) < 1.3;
                let from = u0.max(0.0) - u0;
                let to = u1.min(a.distance(z)) - u0;
                (along && to > from).then(|| [from, to].map(|u| u / (u1 - u0)))
            })
            .collect();
        shared.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut reach = 0.0f32;
        let mut sum = 0.0;
        for [from, to] in shared {
            sum += (to - from.max(reach)).max(0.0);
            reach = reach.max(to);
        }
        sum > 0.5
    }
}

/// A front on one of its lines.
struct Elevation<'a> {
    c: &'a Ctx<'a>,
    f: Frame,
    len: f32,
    s: &'a Front,
    d: Detail,
}

/// An opening, with the points of the head from left to right.
struct Hole {
    r: [f32; 4],
    head: Vec<[f32; 2]>,
}

impl Hole {
    fn new(u: f32, s: &Row, d: Detail) -> Self {
        let r = [u - s.w / 2.0, u + s.w / 2.0, s.v, s.v + s.h];
        let rise = s.rise.min(s.w / 2.0);
        let n = match d {
            Detail::Near if rise > s.w * 0.4 => 12,
            Detail::Near => 6,
            Detail::Middle => 6,
            Detail::Far => 0,
        };
        let head = if rise > 0.0 && n > 0 {
            arc(r, rise, n)
        } else {
            vec![]
        };
        Self { r, head }
    }
}

/// Points of the circle through the springing and the crown.
fn arc([u0, u1, _, v1]: [f32; 4], rise: f32, n: u32) -> Vec<[f32; 2]> {
    let half = (u1 - u0) / 2.0;
    let radius = (half * half + rise * rise) / (2.0 * rise);
    let spread = (half / radius).min(1.0).asin();
    (0..=n)
        .map(|i| {
            let a = spread * (2.0 * i as f32 / n as f32 - 1.0);
            let v = v1 - radius + radius * a.cos();
            [(u0 + u1) / 2.0 + radius * a.sin(), v]
        })
        .collect()
}

impl Elevation<'_> {
    /// Height of the pavement above the base, `d` out from the wall.
    fn ground(&self, u: f32, d: f32) -> f32 {
        let at = self.f.at(u, 0.0, d);
        let world = self.c.origin + at.as_dvec3();
        (self.c.ground)(world.truncate().as_vec2()) - world.z as f32
    }

    fn near(&self) -> bool {
        self.d == Detail::Near
    }

    fn skin(&self, f: Finish) -> Skin {
        f.skin(self.c.palette)
    }

    fn paint(&self, t: Tone) -> Skin {
        self.c.palette.painted(t.0)
    }

    fn draw(&self, b: &mut Builder) {
        self.wall(b);
        self.crest(b);
        for r in &self.s.rows {
            self.row(b, r);
        }
        self.trim(b);
        for s in &self.s.boards {
            self.boards(b, s);
        }
        for r in &self.s.recesses {
            self.recess(b, r);
        }
        for g in &self.s.curtains {
            self.glazing(b, g);
        }
        for a in &self.s.awnings {
            self.awning(b, a);
        }
        for s in &self.s.ribbons {
            self.ribbon(b, s);
        }
        for s in &self.s.folds {
            self.fold(b, s);
        }
        for s in &self.s.blocks {
            self.block(b, s);
        }
        for s in &self.s.grilles {
            self.grille(b, s);
        }
        for s in &self.s.gables {
            self.gable(b, s);
        }
        for s in &self.s.hips {
            self.hip(b, s);
        }
        for s in &self.s.gambrels {
            self.gambrel(b, s);
        }
        for s in &self.s.sheds {
            self.shed(b, s);
        }
        for s in &self.s.turrets {
            self.turret(b, s);
        }
        if self.d == Detail::Far {
            return;
        }
        for s in &self.s.shapes {
            self.shape(b, s);
        }
        for s in &self.s.signs {
            self.sign(b, s);
        }
        for s in &self.s.rods {
            self.rods(b, s);
        }
        for s in &self.s.canopies {
            self.canopy(b, s);
        }
        for s in &self.s.rails {
            self.rail(b, s);
        }
        for s in &self.s.flags {
            self.flag(b, s);
        }
        for p in &self.s.patios {
            self.patio(b, p);
        }
        for g in &self.s.gates {
            self.gate(b, g);
        }
        for s in &self.s.inlays {
            self.inlay(b, s);
        }
        if self.near() {
            for s in &self.s.access {
                self.access(b, s);
            }
            for l in &self.s.lamps {
                self.lamps(b, l);
            }
            for l in &self.s.lanterns {
                self.lantern(b, l);
            }
        }
    }

    /// The masonry around the openings.
    fn wall(&self, b: &mut Builder) {
        let [low, high] = self.s.v;
        let mut holes: Vec<[f32; 4]> = Vec::new();
        if self.near() {
            for r in self
                .s
                .rows
                .iter()
                .filter(|r| !matches!(r.kind, Kind::Blind))
            {
                holes.extend(
                    r.at.centers(self.len)
                        .iter()
                        .map(|u| Hole::new(*u, r, self.d).r),
                );
            }
            for r in &self.s.recesses {
                let hole = |u: f32| [u - r.w / 2.0, u + r.w / 2.0, r.v, r.v + r.h];
                holes.extend(r.at.centers(self.len).into_iter().map(hole));
            }
        }
        // Few strips run through more than one row of openings, when each row
        // has a course of the wall.
        let mut cuts: Vec<f32> = self.s.walls.iter().map(|w| w.0).collect();
        cuts.extend(holes.iter().flat_map(|h| [h[2], h[3]]));
        cuts.extend([low, high]);
        cuts.retain(|v| (low..=high).contains(v));
        cuts.sort_by(f32::total_cmp);
        cuts.dedup_by(|a, b| *a - *b < 0.02);
        let mut from = low;
        if low == 0.0 {
            // Down to the lowest ground.
            let foot = self.skin(self.s.walls[0].1).shaded(0.62);
            b.rect(foot, &self.f, 0.0, self.len, -0.8, 0.0, 0.0);
        }
        for (i, v) in cuts.iter().enumerate().skip(1) {
            let mid = (from + v) / 2.0;
            let within = |v: f32, h: &[f32; 4]| h[2] < v && h[3] > v;
            // Courses with the same surface and no openings merge.
            let next = cuts.get(i + 1).map(|n| (v + n) / 2.0);
            let same = next.is_some_and(|n| {
                !holes.iter().any(|h| within(mid, h) || within(n, h))
                    && self.zone(mid) == self.zone(n)
            });
            if same {
                continue;
            }
            let mut open: Vec<_> = holes.iter().filter(|h| within(mid, h)).copied().collect();
            open.sort_by(|a, b| a[0].total_cmp(&b[0]));
            let s = self.skin(self.s.walls[self.zone(mid)].1);
            let mut u = 0.0;
            for h in open.into_iter().chain([[self.len; 4]]) {
                if from == 0.0 {
                    b.soiled(s, &self.f, [u, h[0], from, *v], 0.0);
                } else {
                    b.rect(s, &self.f, u, h[0], from, *v, 0.0);
                }
                u = h[1];
            }
            from = *v;
        }
    }

    /// Index of the surface at a height.
    fn zone(&self, v: f32) -> usize {
        let last = self.s.walls.len() - 1;
        let at = self.s.walls.iter().position(|w| v < w.0);
        at.unwrap_or(last)
    }

    fn boards(&self, b: &mut Builder, s: &Boards) {
        let ([u0, u1], [v0, v1]) = (s.u.on(self.len), s.v);
        let taken = self.taken([u0, u1, v0, v1]);
        if taken.is_empty() {
            b.rect(self.paint(s.gap), &self.f, u0, u1, v0, v1, 0.03);
        }
        // Boards far away blend into broad stripes.
        let (merged, out) = match self.d {
            Detail::Near => (1.0, 0.06),
            Detail::Middle => (3.0, 0.09),
            Detail::Far => (8.0, 0.15),
        };
        let rows = ((v1 - v0) / (s.board * merged)).round().max(1.0);
        let bays = match self.d {
            Detail::Near => ((u1 - u0) / s.bay).round().max(1.0),
            _ => 1.0,
        };
        let (h, w) = ((v1 - v0) / rows, (u1 - u0) / bays);
        let bond = s.bond && bays > 1.0;
        let (joint, low, high) = if s.bond {
            (0.006, 0.02, 0.97)
        } else {
            (0.05, 0.06, 0.86)
        };
        let across = bays as u32 + u32::from(bond);
        for k in 0..rows as u32 * across {
            let (row, bay) = (k / across, k % across);
            let shift = if bond && row % 2 == 1 { w / 2.0 } else { 0.0 };
            let pick = (row * 7 + bay * 5 + row * row * (bay + 3)) as usize % s.colors.len();
            let (u, v) = (u0 + w * bay as f32 - shift, v0 + h * row as f32);
            let skin = self.paint(s.colors[pick]);
            let (foot, top) = (v + h * low, v + h * high);
            let mut from = u.max(u0) + joint;
            let end = (u + w).min(u1) - joint;
            for t in taken.iter().filter(|t| t[2] < top && t[3] > foot) {
                if t[0].min(end) > from + 0.05 {
                    b.rect(skin, &self.f, from, t[0].min(end), foot, top, out);
                }
                from = from.max(t[1]);
            }
            if end > from + 0.05 {
                b.rect(skin, &self.f, from, end, foot, top, out);
            }
        }
    }

    /// Openings and piers within a field, from left to right.
    fn taken(&self, [u0, u1, v0, v1]: [f32; 4]) -> Vec<[f32; 4]> {
        let rows = self.s.rows.iter().map(|r| (&r.at, r.w, [r.v, r.v + r.h]));
        let piers = self.s.piers.iter().map(|p| (&p.at, p.w, p.v));
        let mut all: Vec<[f32; 4]> = rows
            .chain(piers)
            .flat_map(|(at, w, [a, z])| {
                let half = w / 2.0;
                let near = at.centers(self.len).into_iter();
                near.map(move |u| [u - half, u + half, a, z])
            })
            .filter(|t| t[0] < u1 && t[1] > u0 && t[2] < v1 && t[3] > v0)
            .collect();
        all.sort_by(|a, b| a[0].total_cmp(&b[0]));
        all
    }

    fn crest(&self, b: &mut Builder) {
        let base = self.s.v[1];
        let wall = self.skin(self.s.walls[self.zone(base)].1);
        let coping = self.s.coping.map(|c| self.skin(c));
        let back = self.f.flipped();
        const THICK: f32 = 0.4;
        for w in self.s.crest.windows(2) {
            let ([u0, v0], [u1, v1]) = (w[0], w[1]);
            if u1 - u0 > 0.01 {
                let low = [Vec2::new(u0, base), Vec2::new(u1, base)];
                let uv = [low[0], low[1], Vec2::new(u1, v1), Vec2::new(u0, v0)];
                let on = |p: Vec2| self.f.at(p.x, p.y, 0.0);
                b.quad_uv(wall, uv.map(on), uv);
                let behind = [uv[1], uv[0], uv[3], uv[2]];
                b.quad_uv(wall, behind.map(|p| back.at(-p.x, p.y, THICK)), behind);
            }
            let Some(s) = coping else { continue };
            let at = |u: f32, v: f32, d: f32| self.f.at(u, v, d);
            let (t, out) = (0.16, 0.14);
            b.quad(
                s,
                [
                    at(u0, v0, out),
                    at(u1, v1, out),
                    at(u1, v1 + t, out),
                    at(u0, v0 + t, out),
                ],
            );
            b.quad(
                s,
                [
                    at(u0, v0 + t, out),
                    at(u1, v1 + t, out),
                    at(u1, v1 + t, -THICK),
                    at(u0, v0 + t, -THICK),
                ],
            );
        }
    }

    fn row(&self, b: &mut Builder, s: &Row) {
        let f = &self.f;
        for u in s.at.centers(self.len) {
            let h = Hole::new(u, s, self.d);
            if let (Kind::Blind, Some(hood)) = (s.kind, &s.hood) {
                self.hood(b, &h, hood);
                continue;
            }
            let wall = self.s.walls[self.zone((h.r[3] + s.v) / 2.0 + s.h * 0.4)].1;
            let wall = self.skin(wall);
            self.fill(b, s, &h, wall);
            if self.d == Detail::Far {
                continue;
            }
            let [u0, u1, v0, v1] = h.r;
            // Corners of the wall above the arch.
            let d = if self.near() { 0.0 } else { 0.035 };
            for w in h.head.windows(2) {
                let ([a, x], [z, y]) = (w[0], w[1]);
                let uv = [[a, x], [z, y], [z, v1], [a, v1]].map(Vec2::from);
                b.quad_uv(wall, uv.map(|q| f.at(q.x, q.y, d)), uv);
            }
            if let Some(hood) = &s.hood {
                self.hood(b, &h, hood);
            }
            if let Some(sill) = s.sill {
                let sill = self.skin(sill);
                if self.near() {
                    let omit = skip::BACK;
                    b.bar(
                        sill,
                        f,
                        u0 - 0.1,
                        u1 + 0.1,
                        v0 - 0.16,
                        v0,
                        -0.02,
                        0.08,
                        omit,
                    );
                } else {
                    b.rect(sill, f, u0 - 0.1, u1 + 0.1, v0 - 0.16, v0, 0.03);
                }
            }
            if self.d == self.c.finest && s.glass == Glass::Shop && s.v < 2.0 {
                let to = f.n * 0.55 - f.up * 0.83;
                let color = [1.0, 0.82, 0.6];
                let at = f.at(u, v1 - 0.4, -0.1);
                self.c.spot(at, to, color, 45.0 * s.w.min(4.0), 12.0);
            }
        }
    }

    /// The stretches of a band which cross no opening.
    fn clear(&self, u: [f32; 2], s: &Band) -> Vec<[f32; 2]> {
        let top = s.v + s.steps.iter().map(|x| x.0).sum::<f32>();
        let mut holes: Vec<[f32; 2]> = (self.s.rows.iter())
            .filter(|r| !matches!(r.kind, Kind::Blind) && r.v < s.v && r.v + r.h > top)
            .flat_map(|r| r.at.centers(self.len).into_iter().map(|c| (c, r.w / 2.0)))
            .map(|(c, half)| [c - half, c + half])
            .collect();
        holes.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut from = u[0];
        let mut out = Vec::new();
        for [a, z] in holes {
            out.push([from, a.min(u[1])]);
            from = from.max(z);
        }
        out.push([from, u[1]]);
        out.retain(|s| s[1] - s[0] > 0.02);
        out
    }

    fn fill(&self, b: &mut Builder, s: &Row, h: &Hole, wall: Skin) {
        let (f, p) = (&self.f, self.c.palette);
        let [u0, u1, v0, v1] = h.r;
        let depth = if matches!(s.kind, Kind::Void) {
            1.6
        } else {
            s.recess
        };
        let d = if self.near() { -depth } else { 0.03 };
        if self.near() && h.head.is_empty() {
            facades::reveal(b, f, wall, h.r, depth);
        } else if self.near() {
            let mut line = vec![[u1, v0]];
            line.extend(h.head.iter().rev());
            line.push([u0, v0]);
            line.push([u1, v0]);
            let sky = (u32::from(b.sky) * 3 / 4) as u8;
            b.shaded(sky, |b| {
                for w in line.windows(2) {
                    let at = |q: [f32; 2], d: f32| f.at(q[0], q[1], d);
                    let [a, z] = [w[0], w[1]];
                    b.quad(wall, [at(a, 0.0), at(z, 0.0), at(z, -depth), at(a, -depth)]);
                }
            });
        }
        let frame = s.frame.0;
        match s.kind {
            Kind::Blind => {}
            Kind::Void => b.shaded(20, |b| b.rect(p.void, f, u0, u1, v0, v1, d)),
            Kind::Door => {
                self.doors(b, f, h.r, d, s.frame);
                if s.h > 2.4 {
                    let w = Window::new(s.glass, frame, 1, 1);
                    facades::window(b, p, f, [u0, u1, v0 + 2.3, v1], d, &w, self.d);
                }
            }
            Kind::Window => {
                let w = Window::new(s.glass, frame, s.lights[0], s.lights[1]);
                facades::window(b, p, f, h.r, d, &w, self.d);
                if s.glass == Glass::Dark {
                    let gap = if self.near() { 0.002 } else { 0.03 };
                    b.rect(p.film, f, u0, u1, v0, v1, d + gap);
                }
            }
        }
        if self.near() && !matches!(s.kind, Kind::Void) {
            // The frame follows the arch.
            let s = Skin::new(p.paint, frame);
            self.ring(b, s, &h.head, -0.07, [d, d + 0.045]);
        }
    }

    /// Band along an arch, `thick` outside of the line, or inside when negative.
    fn ring(&self, b: &mut Builder, s: Skin, head: &[[f32; 2]], thick: f32, [d0, d1]: [f32; 2]) {
        if head.len() < 2 {
            return;
        }
        let n = head.len() - 1;
        // The circle's center lies below the crown.
        let (a, m) = (Vec2::from(head[0]), Vec2::from(head[n / 2]));
        let (half, rise) = (m.x - a.x, m.y - a.y);
        let center = Vec2::new(m.x, m.y - (half * half + rise * rise) / (2.0 * rise));
        let shifted = |q: [f32; 2]| {
            let q = Vec2::from(q);
            q + (q - center).normalize() * thick
        };
        let mut along = 0.0;
        for w in head.windows(2) {
            let mut inner = w.iter().map(|q| Vec2::from(*q)).collect::<Vec<_>>();
            let mut outer = w.iter().map(|q| shifted(*q)).collect::<Vec<_>>();
            if thick < 0.0 {
                std::mem::swap(&mut inner, &mut outer);
            }
            let at = |q: Vec2, d: f32| self.f.at(q.x, q.y, d);
            let len = outer[0].distance(outer[1]);
            let t = thick.abs();
            // Bricks stand on end around the arch.
            let uv = [
                [0.0, along],
                [0.0, along + len],
                [t, along + len],
                [t, along],
            ];
            let front = [inner[0], inner[1], outer[1], outer[0]];
            b.quad_uv(s, front.map(|q| at(q, d1)), uv.map(Vec2::from));
            if self.near() {
                b.quad(
                    s,
                    [
                        at(outer[0], d1),
                        at(outer[1], d1),
                        at(outer[1], d0),
                        at(outer[0], d0),
                    ],
                );
                b.quad(
                    s,
                    [
                        at(inner[1], d1),
                        at(inner[0], d1),
                        at(inner[0], d0),
                        at(inner[1], d0),
                    ],
                );
            }
            along += len;
        }
    }

    fn hood(&self, b: &mut Builder, h: &Hole, s: &Hood) {
        let skin = self.skin(s.finish);
        let [u0, u1, _, v1] = h.r;
        let out = if self.near() { s.out } else { s.out.max(0.05) };
        let omit = if self.near() {
            skip::BACK
        } else {
            !skip::FRONT
        };
        if h.head.is_empty() {
            b.bar(
                skin,
                &self.f,
                u0 - 0.12,
                u1 + 0.12,
                v1,
                v1 + s.thick,
                0.0,
                out,
                omit,
            );
        } else {
            self.ring(b, skin, &h.head, s.thick, [0.0, out]);
        }
        if s.key > 0.0 && self.near() {
            let (u, w) = ((u0 + u1) / 2.0, 0.13);
            b.bar(
                skin,
                &self.f,
                u - w,
                u + w,
                v1 - 0.05,
                v1 + s.key,
                0.0,
                out + 0.05,
                omit,
            );
        }
    }

    fn trim(&self, b: &mut Builder) {
        let f = &self.f;
        let near = self.near();
        for s in &self.s.bands {
            let deep = s.steps.iter().map(|x| x.1).fold(0.0, f32::max);
            let skin = self.skin(s.finish);
            let u = s.u.on(self.len);
            if near || deep >= 0.2 {
                for u in self.clear(u, s) {
                    facades::cornice(b, f, skin, u, s.v, &s.steps);
                }
            } else if self.d == Detail::Middle {
                let h: f32 = s.steps.iter().map(|x| x.0).sum();
                b.rect(skin, f, u[0], u[1], s.v, s.v + h, deep.max(0.05));
            }
        }
        for s in &self.s.piers {
            let skin = self.skin(s.finish);
            let [v0, v1] = s.v;
            let top = self.s.v[1];
            for u in s.at.centers(self.len) {
                let (a, z) = (u - s.w / 2.0, u + s.w / 2.0);
                let omit = skip::BACK | if v1 > top { skip::TOP } else { 0 };
                b.bar(skin, f, a, z, v0, v1.min(top), 0.0, s.out, omit);
                b.bar(
                    skin,
                    f,
                    a,
                    z,
                    v0.max(top),
                    v1,
                    -s.w * 0.7,
                    s.out,
                    skip::BOTTOM,
                );
                if s.cap > 0.0 && self.d != Detail::Far {
                    let back = if v1 > top { -s.w * 0.7 - 0.08 } else { 0.0 };
                    let cap = self.s.coping.unwrap_or(s.finish);
                    let (a, z, out) = (a - 0.08, z + 0.08, s.out + 0.08);
                    b.bar(self.skin(cap), f, a, z, v1, v1 + s.cap, back, out, 0);
                }
            }
        }
        for s in &self.s.panels {
            let skin = self.skin(s.finish);
            let [a, z] = s.u.on(self.len);
            let [v0, v1] = s.v;
            let top = self.s.v[1];
            let omit = if near { skip::BACK } else { !skip::FRONT };
            b.bar(skin, f, a, z, v0, v1.min(top), 0.0, s.out, omit);
            b.bar(skin, f, a, z, v0.max(top), v1, -0.35, s.out, skip::BOTTOM);
            if near && s.holes[0] > 0 {
                let hole = Skin::new(self.c.palette.void, crate::kit::WHITE);
                let (w, h) = ((z - a) / s.holes[0] as f32, (v1 - v0) / s.holes[1] as f32);
                for i in 0..s.holes[0] * s.holes[1] {
                    let (x, y) = (i % s.holes[0], i / s.holes[0]);
                    let (u, v) = (a + (x as f32 + 0.5) * w, v0 + (y as f32 + 0.5) * h);
                    let (w, h) = (w * 0.27, h * 0.27);
                    b.rect(hole, f, u - w, u + w, v - h, v + h, s.out + 0.006);
                }
            }
        }
        for s in &self.s.teeth {
            let [w, h, out] = s.size;
            let [a, z] = s.u.on(self.len);
            if !near && (out < 0.25 || self.d == Detail::Far) {
                continue;
            }
            let n = ((z - a) / s.step).round().max(1.0) as u32;
            let step = (z - a) / n as f32;
            for i in 0..n {
                let u = a + (i as f32 + 0.5) * step;
                let skin = self.skin(s.finish);
                let omit = skip::BACK | skip::TOP;
                if out < 0.25 {
                    b.bar(
                        skin,
                        f,
                        u - w / 2.0,
                        u + w / 2.0,
                        s.v,
                        s.v + h,
                        0.0,
                        out,
                        omit,
                    );
                    continue;
                }
                // Brackets taper toward the wall below.
                let (l, r) = (u - w / 2.0, u + w / 2.0);
                b.bar(skin, f, l, r, s.v + h * 0.55, s.v + h, 0.0, out, omit);
                b.bar(skin, f, l, r, s.v, s.v + h * 0.55, 0.0, out * 0.5, omit);
            }
        }
    }

    fn glazing(&self, b: &mut Builder, s: &Glazing) {
        let g = Curtain {
            glass: s.glass,
            spandrel: self.paint(s.bar),
            metal: s.bar.0,
            bay: s.bay,
            story: s.story,
            band: 0.0,
            fin: 0.06,
            fin_width: 0.07,
        };
        let f = self.f.moved(0.0, 0.0, s.out + 0.02);
        facades::curtain(b, self.c.palette, &f, s.u.on(self.len), s.v, &g, self.d);
    }

    fn awning(&self, b: &mut Builder, s: &Awning) {
        for u in s.at.centers(self.len) {
            let span = [u - s.w / 2.0, u + s.w / 2.0];
            facades::awning(b, &self.f, span, s.v, s.out, [s.cloth.0; 2]);
            if self.near() && !s.text.is_empty() {
                let t = Text::new(Font::Sans, 0.15, rgb(0xe8e4d8));
                let at = [u, s.v[0] + 0.05, s.out];
                let max = s.w * 0.9;
                self.c.palette.write_within(b, &self.f, t, at, max, &s.text);
            }
        }
    }

    fn sign(&self, b: &mut Builder, s: &Sign) {
        let p = self.c.palette;
        let ink = if s.lit { Ink::Lit } else { Ink::Paint };
        let t = Text::new(s.font, s.h, s.color.0).ink(ink);
        for u in s.at.centers(self.len) {
            if let (Some(edge), true) = (s.solid, self.near()) {
                let skins = [s.color, edge].map(|t| self.paint(t));
                let half = s.h * 0.2 * s.text.chars().count() as f32;
                let f = self.f.moved(0.0, s.v, 0.0);
                let depth = [s.out - 0.08, s.out];
                letters::raised(
                    b,
                    skins,
                    &f,
                    (s.font, s.h),
                    [u - half, u + half],
                    depth,
                    &s.text,
                );
                continue;
            }
            let Some(board) = s.blade else {
                p.write(b, &self.f, t, [u, s.v, s.out], &s.text);
                continue;
            };
            let n = s.text.chars().count() as f32;
            let (w, tall) = (s.h * 1.7, s.h * 1.25 * n + s.h * 0.5);
            let (d0, d1) = (0.35, 0.35 + w);
            let half = 0.1;
            let low = s.v - tall;
            b.bar(
                self.paint(board),
                &self.f,
                u - half,
                u + half,
                low,
                s.v,
                d0,
                d1,
                0,
            );
            for turn in [1.0, -1.0] {
                let r = self.f.n * -turn;
                let o = self.f.at(u + half * turn, 0.0, d0 + w / 2.0);
                let g = Frame {
                    o,
                    r,
                    n: self.f.r * turn,
                    ..self.f
                };
                for (i, c) in s.text.chars().enumerate() {
                    let v = s.v - s.h * 1.25 * (i as f32 + 1.0);
                    p.write(b, &g, t, [0.0, v, 0.0], c.encode_utf8(&mut [0; 4]));
                }
            }
        }
    }

    fn lamps(&self, b: &mut Builder, s: &Lamps) {
        let (f, skin) = (&self.f, self.paint(s.color));
        for u in s.at.centers(self.len) {
            let path = [
                f.at(u, s.v, 0.0),
                f.at(u, s.v + 0.3, s.out * 0.45),
                f.at(u, s.v + 0.22, s.out * 0.9),
                f.at(u, s.v, s.out),
            ];
            b.pipe(skin, &path, 0.016, 5);
            let head = f.at(u, s.v - 0.16, s.out);
            b.lathe(skin, head, &[(0.17, 0.0), (0.05, 0.13), (0.03, 0.2)], 8);
            let lens = self.c.palette.lamp(Lamp::Warm);
            b.disc(lens, head + Vec3::Z * 0.01, -Vec3::Z, 0.13, 8);
            if self.d == self.c.finest {
                let to = -Vec3::Z - f.n * 0.35;
                let color = [1.0, 0.8, 0.56];
                self.c.spot(head, to, color, s.candela, 9.0);
                self.c.wash(head, f.n + Vec3::Z * 0.75, color, s.candela);
            }
        }
    }

    fn patio(&self, b: &mut Builder, s: &Patio) {
        let f = &self.f;
        let [a, z] = s.u.on(self.len);
        let deck = Skin::new(Surface::ConcreteWall.into(), rgb(0xe6e2da));
        b.bar(
            deck,
            f,
            a,
            z,
            -0.4,
            s.h,
            0.0,
            s.out,
            skip::BACK | skip::BOTTOM,
        );
        let rail = self.paint(s.rail);
        let (d0, d1) = (s.out - 0.1, s.out - 0.05);
        for (v, t) in [(1.02, 0.05), (0.12, 0.03)] {
            let v = s.h + v;
            b.bar(rail, f, a, z, v, v + t, d0, d1, 0);
            for u in [a + 0.03, z - 0.08] {
                b.bar(rail, f, u, u + 0.05, v, v + t, 0.0, d0, 0);
            }
        }
        let step = if self.near() { 0.13 } else { 1.6 };
        let n = ((z - a) / step) as u32;
        for i in 0..=n {
            let u = a + (z - a - 0.05) * i as f32 / n as f32;
            let post = i % 12 == 0 || !self.near();
            let w = if post { 0.05 } else { 0.014 };
            let omit = skip::CAPS | if post { 0 } else { skip::BACK };
            b.bar(rail, f, u, u + w, s.h, s.h + 1.02, d0, d0 + w, omit);
        }
    }

    fn gate(&self, b: &mut Builder, s: &Gate) {
        let iron = self.paint(s.color);
        let f = self.f.moved(0.0, 0.0, s.out);
        for u in s.at.centers(self.len) {
            let r = [u - s.w / 2.0, u + s.w / 2.0, 0.0, s.h];
            let spring = s.h - s.w * 0.3;
            for x in [r[0], r[1]] {
                b.tube(
                    iron,
                    f.at(x, 0.0, 0.0),
                    f.at(x, spring, 0.0),
                    0.05,
                    0.05,
                    6,
                    false,
                );
            }
            for up in [0.0, 0.5] {
                let head = arc([r[0], r[1], 0.0, s.h + up], s.w * 0.3, 10);
                let ends = [[r[0], spring], [r[1], spring]];
                let path: Vec<Vec3> = std::iter::once(&ends[0])
                    .chain(&head)
                    .chain(&ends[1..])
                    .map(|q| f.at(q[0], q[1], 0.0))
                    .collect();
                b.pipe(iron, &path, 0.03, 5);
            }
            let n = s.text.chars().count() as u32;
            let head = arc([r[0], r[1], 0.0, s.h], s.w * 0.3, n + 1);
            let t = Text::new(Font::Poster, 0.38, rgb(0xffe2b0)).ink(Ink::Lit);
            for g in [f, f.flipped()] {
                let away = g.r.dot(f.r) < 0.0;
                for (i, c) in s.text.chars().enumerate() {
                    let k = if away { n as usize - i } else { i + 1 };
                    let [x, v] = head[k];
                    let x = if away { -x } else { x };
                    let at = [x, v + 0.07, 0.04];
                    self.c
                        .palette
                        .write(b, &g, t, at, c.encode_utf8(&mut [0; 4]));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_parse_and_openings_fit() {
        for k in KNOWN.iter() {
            assert_eq!(
                k.part.iter().filter(|p| p.fronts).count(),
                usize::from(!k.front.is_empty()),
                "{}: one part draws the fronts",
                k.name
            );
            for f in &k.front {
                for [a, z] in &f.lines {
                    let len = Vec2::from(*a).distance(Vec2::from(*z));
                    for r in &f.rows {
                        for u in r.at.centers(len) {
                            assert!(
                                u - r.w / 2.0 >= 0.0
                                    && u + r.w / 2.0 <= len
                                    && r.v >= f.v[0]
                                    && r.v + r.h <= f.v[1],
                                "{}: opening at {u}, {} leaves the wall",
                                k.name,
                                r.v
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn positions_count_from_either_end() {
        let list = Along::List(vec![1.0, -1.0]);
        assert_eq!(list.centers(10.0), [1.0, 9.0]);
        let even = Along::Even {
            n: 2,
            inset: [1.0, 1.0],
            each: 2,
            step: 1.0,
        };
        assert_eq!(even.centers(9.0), [2.25, 3.25, 5.75, 6.75]);
    }
}
