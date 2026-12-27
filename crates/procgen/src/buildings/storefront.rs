//! Shop fronts, as seen from a bus a few meters away.

use std::cell::RefCell;

use glam::{DVec3, Vec2, Vec3};
use rtd_render::Surface;

use super::Ctx;
use super::commercial::LIMESTONE;
use super::district::{District, in_boulder};
use super::lot::{Lot, Wall};
use crate::facades::{self, Detail, Fill, Opening, Window, shelf_down};
use crate::kit::{Builder, Color, Frame, Rng, Skin, WHITE, Within, rgb, shade, skip};
use crate::names::{self, Line, Trade};
use crate::palette::{self, Align, Font, Glass, Ink, Lamp, Text};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Style {
    /// Pilasters, paneled bulkheads, transoms, and a recessed door: 1890 to
    /// 1930.
    Traditional,
    /// Plate glass in thin aluminum under a flat canopy: 1945 to 1975.
    Aluminum,
    /// Tall dark frames: remodeled since 2000.
    Modern,
    /// A painted wall with small barred windows and a steel door.
    Barred,
    /// Windows from the waist up under a sloped canopy of shakes: 1950 to
    /// 1975.
    Tavern,
}

/// Where customers go in and out of a shop.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    /// On the floor, at the leaf.
    pub sill: DVec3,
    /// On the walk, past the steps.
    pub foot: DVec3,
    /// The way out, in radians counterclockwise from east.
    pub heading: f64,
    pub line: Line,
    pub vacant: bool,
}

const DARK: Color = rgb(0x232425);
/// Depth of the entry between the windows of traditional shops.
const ENTRY: f32 = 0.95;
/// Height of the steel beam over the windows of modern shops.
const BEAM: f32 = 0.24;

/// Height of the board along the edge of a tavern's canopy.
const FASCIA: f32 = 0.42;

/// How many panes stand side by side in a window.
fn panes_across(wide: f32) -> f32 {
    (wide / 1.9).round().max(1.0)
}

struct Shop<'a> {
    c: &'a Ctx<'a>,
    w: &'a Wall,
    f: Frame,
    wall: Skin,
    trim: Skin,
    /// Left, right, ground, and top.
    r: [f32; 4],
    /// Bottom of the sign band.
    head: f32,
    /// How much of the band the eaves hide.
    eaves: f32,
    line: Line,
    name: String,
    kind: &'static str,
    /// Main color of the signs.
    hue: Color,
    ink: Color,
    font: Font,
    vacant: bool,
    open: bool,
    glows: bool,
    age: f32,
    number: u32,
    /// Whether the one tall sign over the walk of this part of the block hangs
    /// here.
    landmark: bool,
    /// How many shops have an awning.
    awnings: f32,
    /// Too small for a sign or a roof over the walk.
    kiosk: bool,
    /// What the posters in the windows say so far.
    posted: RefCell<Vec<&'static str>>,
    d: Detail,
}

/// Who rents a shop, and how they paint.
pub struct Tenant {
    pub name: String,
    kind: &'static str,
    line: Line,
    /// Main color of the signs.
    pub hue: Color,
    pub ink: Color,
    pub font: Font,
    pub vacant: bool,
    /// Whether customers still come after dark.  Closed shops turn off most
    /// lamps.
    pub open: bool,
    /// Whether the signs shine after dark.
    glows: bool,
    wall: Skin,
    /// Wear of letters painted on the wall, to 1.
    pub age: f32,
}

impl Tenant {
    /// `at` is the middle of the front in the world.
    fn new(trade: Trade, style: Style, wall: Skin, at: Vec2, rng: &mut Rng) -> Self {
        let (name, kind) = names::shop_at(trade, at);
        let line = names::line(kind);
        let hue = match line {
            Line::Drink | Line::Corner => rng.pick(&[
                rgb(0xb3221c),
                rgb(0x1c3f7a),
                rgb(0xe0b21e),
                rgb(0x16171a),
                rgb(0x1e6b3a),
            ]),
            Line::Food => rng.pick(&[
                rgb(0x7a1f1f),
                rgb(0xd8752a),
                rgb(0x1f4a33),
                rgb(0xe9e4d8),
                rgb(0x222326),
                rgb(0x1a6a74),
            ]),
            Line::Personal => rng.pick(&[
                rgb(0x5b3a6e),
                rgb(0x16171a),
                rgb(0xd4c4b4),
                rgb(0x9c2f4a),
                rgb(0x2c6f7c),
            ]),
            Line::Goods => rng.pick(&[
                rgb(0x1e3a5c),
                rgb(0x222326),
                rgb(0xe9e4d8),
                rgb(0xb5521e),
                rgb(0x3c5a3a),
                rgb(0x7a1f1f),
            ]),
        };
        let light = hue[0] as u32 + hue[1] as u32 + hue[2] as u32 > 430;
        // Tenants paint the brick of their bay.
        let coat = match (style, trade) {
            (Style::Barred | Style::Tavern, _) => 0.75,
            (_, Trade::Colfax) => 0.5,
            (_, Trade::Trendy) => 0.25,
            _ => 0.0,
        };
        let wall = if rng.chance(coat) {
            let color = if rng.chance(0.4) {
                hue
            } else {
                rng.pick(&[
                    rgb(0xe4ddcc),
                    rgb(0x9fb0b0),
                    rgb(0x54595e),
                    rgb(0x8a4a38),
                    rgb(0x6d8a76),
                    rgb(0xc9a064),
                    rgb(0x34485e),
                    rgb(0xd8d2c4),
                ])
            };
            Skin::new(Surface::BrickPainted.into(), color)
        } else {
            wall
        };
        let font = match line {
            Line::Drink | Line::Corner => rng.pick(&[Font::Sans, Font::Poster, Font::Poster]),
            _ => rng.pick(&[
                Font::Sans,
                Font::Poster,
                Font::Script,
                Font::Script,
                Font::Highway,
            ]),
        };
        let vacant = rng.chance(match trade {
            Trade::Colfax => 0.1,
            Trade::Strip | Trade::Trendy => 0.05,
            _ => 0.0,
        });
        let place = u64::from(at.x.to_bits()) << 32 | u64::from(at.y.to_bits());
        let mut place = Rng::new(place);
        let open = !vacant && place.chance(names::evening(kind));
        let glows = open || !vacant && place.chance(0.5);
        // Half of the shops keep their paint fresh, and one in ten lets it go.
        let age = if rng.chance(0.2) {
            0.0
        } else {
            match rng.range(0.0, 1.0) {
                k if k < 0.375 => k * 0.25,
                k if k < 0.875 => 0.1 + k * 0.6,
                k => k * 1.2 - 0.2,
            }
        };
        Self {
            name,
            kind,
            line,
            hue,
            ink: if light { rgb(0x1f2022) } else { rgb(0xf4efe2) },
            font,
            vacant,
            open,
            glows,
            wall,
            age,
        }
    }
}

impl Tenant {
    /// A display window around the corner from the front, by the `left` or the
    /// right end of a wall of length `len`, with the floor at `v0`.
    pub fn corner(&self, len: f32, left: bool, [v0, v1]: [f32; 2]) -> Option<Opening> {
        /// Meters from the corner.
        const POST: f32 = 0.45;
        const SILL: f32 = 0.6;
        let wide = (len - 1.4).min(5.0);
        let head = head(v0, v1);
        if self.vacant || wide < 1.8 || head - v0 < 2.0 {
            return None;
        }
        let middle = POST + wide / 2.0;
        let u = if left { middle } else { len - middle };
        let r = [u - wide / 2.0, u + wide / 2.0, v0, head];
        let win = Window {
            recess: 0.12,
            room: Some(palette::shop_room(r, self.line, self.open, len as u32)),
            ..Window::new(Glass::Shop, DARK, panes_across(wide) as u8, 1)
        };
        let high = head - v0 - SILL;
        Some(Opening::new(u, wide, v0 + SILL, high, Fill::Window(win)))
    }
}

/// Bottom of the sign band of a shop from `v0` to `v1`.
fn head(v0: f32, v1: f32) -> f32 {
    (v0 + (v1 - v0) * 0.74)
        .within(v0 + 2.3, v0 + 3.6)
        .min(v1 - 0.3)
}

/// Brightness of the brighter over the darker of `ink` and a wall.
fn contrast(ink: Color, wall: Skin) -> f32 {
    let base = Surface::ALL.iter().find(|&&s| wall.mat == s.into());
    let base = base.map_or(WHITE, |s| rgb(s.average()));
    let bright = |c: Color, k: Color| {
        let part = |i: usize| (c[i] as f32 * k[i] as f32 / 65025.0).powf(2.2);
        0.05 + 0.21 * part(0) + 0.72 * part(1) + 0.07 * part(2)
    };
    let (a, z) = (bright(ink, WHITE), bright(wall.color, base));
    a.max(z) / a.min(z)
}

/// Cream, or black on walls too pale for cream.
fn clearest(wall: Skin) -> Color {
    let cream = rgb(0xe8e2d2);
    if contrast(cream, wall) > 2.5 {
        cream
    } else {
        DARK
    }
}

/// Sun and dirt dull paint, which reads its wear from the alpha.
pub fn aged(ink: Color, age: f32) -> Color {
    let [r, g, b, _] = shade(ink, 1.0 - 0.23 * age);
    [r, g, b, (255.0 * (1.0 - age)) as u8]
}

/// `ink`, or darker, or cream or black, to stand out from `wall`.
fn readable(ink: Color, wall: Skin) -> Color {
    let dark = shade(ink, 0.55);
    if contrast(ink, wall) > 2.4 {
        ink
    } else if contrast(dark, wall) > 3.0 {
        dark
    } else {
        clearest(wall)
    }
}

/// Row of storefronts along a wall, with a concrete base from the building's
/// base up to each floor.  Floors step down with the walk, from `v0` at most.
#[allow(clippy::too_many_arguments)]
pub fn shops(
    c: &Ctx,
    b: &mut Builder,
    l: &Lot,
    w: &Wall,
    wall: Skin,
    trim: Skin,
    [v0, v1]: [f32; 2],
    trade: Trade,
    rng: &mut Rng,
    d: Detail,
) {
    let foot = Skin::from(Surface::ConcreteWall);
    let bays = bays(l, w, trade, rng);
    if !matches!(trade, Trade::Strip | Trade::Large) && d != Detail::Far {
        let ends: Vec<f32> = bays.iter().map(|b| b.0[0]).chain([w.len]).collect();
        relief(c, b, l, w, [wall, trim], &ends, v1);
    }
    for ([u0, u1], s, r) in bays {
        let high = (0..=4).map(|k| w.ground_at(u0 + (u1 - u0) * k as f32 / 4.0));
        let floor = high.fold(0.0, f32::max).min(v0);
        if floor > 0.02 {
            b.rect(foot, &w.f, u0, u1, 0.0, floor, 0.0);
        }
        shop(c, b, l, w, wall, trim, [u0, u1, floor, v1], trade, s, r, d);
    }
}

/// Whether what stands `out` meters from a wall stays clear of buses, whose
/// mirrors reach over the curb.
fn clear_of_buses(c: &Ctx, f: &Frame, u: f32, out: f32) -> bool {
    walk(c, f, u, out) > 0.7
}

/// From a point `out` meters from a wall to the curb.
fn walk(c: &Ctx, f: &Frame, u: f32, out: f32) -> f32 {
    let edge = c.origin + f.at(u, 0.0, out).as_dvec3();
    let street = c.streets.front(edge.truncate().as_vec2(), 30.0);
    street.map_or(f32::MAX, |h| h.curb())
}

/// Brick piers between shops, and what stands on the parapet of a building with
/// a single story: caps, gables, or steps.
fn relief(
    c: &Ctx,
    b: &mut Builder,
    l: &Lot,
    w: &Wall,
    [wall, trim]: [Skin; 2],
    ends: &[f32],
    v1: f32,
) {
    const HALF: f32 = 0.2;
    /// Out from the wall, and back over the roof.
    const OUT: f32 = 0.09;
    const BACK: f32 = -0.3;
    let f = &w.f;
    let mut rng = l.rng(13);
    let single = l.rise == 0.0 && v1 > l.height - 0.3 && v1 < 7.0;
    let kind = if single { rng.below(10) } else { 9 };
    let capped = kind < 7 && rng.chance(0.7);
    for &u in ends {
        // Buses which turn right cut across the curb at the building's corner.
        let corner = u < HALF || u > w.len - HALF;
        let u = u.within(HALF, w.len - HALF);
        if walk(c, f, u, OUT) < if corner { 3.5 } else { 0.7 } {
            continue;
        }
        let (a, z) = (u - HALF, u + HALF);
        b.bar(wall, f, a, z, w.ground_at(u), v1, 0.0, OUT, skip::BACK);
        if capped {
            let top = v1 + 0.3;
            b.bar(wall, f, a, z, v1, top, BACK, OUT, skip::BOTTOM);
            let e = 0.05;
            b.bar(trim, f, a - e, z + e, top, top + 0.1, BACK - e, OUT + e, 0);
        }
    }
    match kind {
        // A low gable over each wide shop.
        0..=2 => {
            for e in ends.windows(2).filter(|e| e[1] - e[0] > 5.0) {
                let m = (e[0] + e[1]) / 2.0;
                let half = rng.range(1.0, 1.4);
                let line = [(-half, 0.0), (half, 0.0), (half, 0.12), (0.0, 0.62)];
                let line = line.into_iter().chain([(-half, 0.12)]);
                let line: Vec<_> = line.map(|(u, v)| Vec2::new(m + u, v1 + v)).collect();
                plate(b, wall, f, &line, [BACK, 0.02]);
                for (a, z) in [(line[2], line[3]), (line[3], line[4])] {
                    let up = Vec2::new(0.0, 0.08);
                    plate(b, trim, f, &[a, a + up, z + up, z], [BACK - 0.04, 0.07]);
                }
            }
        }
        // Steps up toward the middle.
        3..=5 if w.len > 7.0 => {
            let m = w.len / 2.0;
            for (share, low, high) in [(0.62, 0.0, 0.3), (0.34, 0.3, 0.6)] {
                let half = m * share;
                let (a, z) = (m - half, m + half);
                let (v0, top) = (v1 + low, v1 + high);
                b.bar(wall, f, a, z, v0, top, BACK, 0.015, skip::BOTTOM);
                b.bar(trim, f, a, z, top, top + 0.06, BACK - 0.03, 0.05, 0);
            }
        }
        _ => {}
    }
}

/// Flat piece with a convex `outline`, counterclockwise as seen from the front,
/// between two depths.
fn plate(b: &mut Builder, s: Skin, f: &Frame, outline: &[Vec2], [d0, d1]: [f32; 2]) {
    let at = |p: Vec2, d: f32| f.at(p.x, p.y, d);
    for k in 1..outline.len() - 1 {
        let [p, q, r] = [outline[0], outline[k], outline[k + 1]];
        b.tri(s, [at(p, d1), at(q, d1), at(r, d1)]);
        b.tri(s, [at(p, d0), at(r, d0), at(q, d0)]);
    }
    for (k, &p) in outline.iter().enumerate() {
        let q = outline[(k + 1) % outline.len()];
        b.quad(s, [at(p, d0), at(q, d0), at(q, d1), at(p, d1)]);
    }
}

/// Left and right ends, style, and seed of each shop along a wall.
fn bays(l: &Lot, w: &Wall, trade: Trade, rng: &mut Rng) -> Vec<([f32; 2], Style, Rng)> {
    let width = if trade == Trade::Large { 40.0 } else { 7.5 };
    let n = (w.len / width).round().max(1.0) as u32;
    let each = w.len / n as f32;
    let mut out = Vec::new();
    let mut u = 0.0;
    let mut left = n;
    // One style per building, with a remodeled shop now and then.
    let usual = style(l, trade, rng);
    while left > 0 {
        // Some businesses rent two bays.
        let span = if left > 1 && rng.chance(0.22) { 2 } else { 1 };
        let to = if left == span {
            w.len
        } else {
            u + each * span as f32
        };
        let mut r = Rng::new(rng.bits());
        let s = if r.chance(0.25) {
            style(l, trade, &mut r)
        } else {
            usual
        };
        let line = names::line(names::shop_at(trade, middle(l, w, u, to)).1);
        let low = matches!(trade, Trade::Colfax | Trade::Strip);
        let s = if low && line == Line::Drink && r.chance(0.6) {
            Style::Tavern
        } else {
            s
        };
        out.push(([u, to], s, r));
        u = to;
        left -= span;
    }
    out
}

/// Who rents the shops along `w`, from left to right, given the `rng` that
/// [`shops`] gets there.  Empty where the names must come from the map.
pub fn tenants(l: &Lot, w: &Wall, trade: Trade, mut rng: Rng) -> Vec<Tenant> {
    if known(l) {
        return Vec::new();
    }
    let any = Skin::from(Surface::BrickRed);
    let bays = bays(l, w, trade, &mut rng).into_iter();
    bays.map(|([u0, u1], style, mut seed)| {
        Tenant::new(trade, style, any, middle(l, w, u0, u1), &mut seed)
    })
    .collect()
}

fn middle(l: &Lot, w: &Wall, u0: f32, u1: f32) -> Vec2 {
    l.world + (w.f.at((u0 + u1) / 2.0, 0.0, 0.0).truncate() - l.center)
}

/// Whether riders know the tenants, as in the blocks around Union Station.
fn known(l: &Lot) -> bool {
    let downtown = matches!(l.district, District::LoDo | District::UnionStation);
    downtown && l.src.name.is_some() || crate::stations::plaza::faces(l.world)
}

fn style(l: &Lot, trade: Trade, rng: &mut Rng) -> Style {
    use Style::*;
    match (trade, l.district) {
        (Trade::Colfax, _) => rng.pick(&[
            Traditional,
            Traditional,
            Traditional,
            Traditional,
            Aluminum,
            Aluminum,
            Aluminum,
            Aluminum,
            Modern,
            Modern,
            Tavern,
            Tavern,
            Barred,
        ]),
        (Trade::Strip, _) => rng.pick(&[Aluminum, Aluminum, Aluminum, Aluminum, Tavern]),
        (Trade::Large, _) => Modern,
        (_, District::BoulderCore | District::LoDo) => {
            rng.pick(&[Traditional, Traditional, Traditional, Modern])
        }
        (_, District::Downtown | District::UnionStation) => {
            rng.pick(&[Traditional, Modern, Modern])
        }
        _ => rng.pick(&[
            Traditional,
            Traditional,
            Traditional,
            Aluminum,
            Aluminum,
            Modern,
        ]),
    }
}

/// Whether the one tall sign of about 60 m of street hangs on a front of width
/// `wide` around `at`.  Tall signs stand out only while they are rare.
fn landmark(at: Vec2, f: &Frame, wide: f32) -> bool {
    const EACH: f32 = 60.0;
    let (along, out) = (at.dot(f.r.truncate()), at.dot(f.n.truncate()));
    let part = (along / EACH).floor();
    let place = Rng::at(part, (out / 25.0).round()).range(0.1, 0.9);
    ((part + place) * EACH - along).abs() < wide / 2.0
}

/// Street number at a wall.  Denver counts from Broadway and Ellsworth Avenue,
/// 100 to a block of 100 m eastward and 200 m northward.
fn number(at: Vec2, f: &Frame, rng: &mut Rng) -> u32 {
    let odd = f.n.x + f.n.y > 0.0;
    let along = if in_boulder(at) {
        900.0 + rng.range(0.0, 1200.0)
    } else if f.r.x.abs() > f.r.y.abs() {
        (at.x - 1080.0).abs()
    } else {
        (at.y + 4080.0).abs() * 0.5
    };
    (along as u32 / 2 * 2 + u32::from(odd)).max(10)
}

#[allow(clippy::too_many_arguments)]
fn shop(
    c: &Ctx,
    b: &mut Builder,
    l: &Lot,
    w: &Wall,
    wall: Skin,
    trim: Skin,
    r: [f32; 4],
    trade: Trade,
    style: Style,
    mut rng: Rng,
    d: Detail,
) {
    let [u0, u1, v0, v1] = r;
    let at = middle(l, w, u0, u1);
    let t = Tenant::new(trade, style, wall, at, &mut rng);
    let s = Shop {
        c,
        w,
        f: w.f,
        wall: t.wall,
        // Blocks this small would show a cut piece of a rubble wall.
        trim: if trim.mat == Surface::Stone.into() {
            Skin::new(Surface::ConcretePanel.into(), LIMESTONE)
        } else {
            trim
        },
        r,
        head: head(v0, v1),
        eaves: if l.rise > 0.0 && v1 > l.height - 0.3 {
            0.45
        } else {
            0.0
        },
        line: t.line,
        name: t.name,
        kind: t.kind,
        hue: t.hue,
        ink: t.ink,
        font: t.font,
        vacant: t.vacant,
        open: t.open,
        glows: t.glows,
        age: t.age,
        number: number(at, &w.f, &mut rng),
        landmark: landmark(at, &w.f, u1 - u0),
        awnings: if trade == Trade::Colfax { 0.7 } else { 0.5 },
        kiosk: l.area < 20.0,
        posted: RefCell::default(),
        d,
    };
    if d == Detail::Far {
        s.far(b);
        return;
    }
    // A bus along the wall would hit even a narrow canopy.
    let style = if style == Style::Tavern && !s.sheltered(0.4) {
        Style::Modern
    } else {
        style
    };
    let (door, band) = match style {
        Style::Traditional => (s.traditional(b, &mut rng), s.wall),
        Style::Aluminum => s.aluminum(b, &mut rng),
        Style::Modern => (s.modern(b, &mut rng), s.wall),
        Style::Barred => (s.barred(b, &mut rng), s.wall),
        Style::Tavern => (s.tavern(b, &mut rng), s.wall),
    };
    // Trees and people stand in front of wide walks; doors open onto narrow
    // ones.
    let walk = w.street.map_or(3.0, |h| h.curb());
    if !known(l) {
        s.signs(b, style, door, band, &mut rng);
    }
    if d == Detail::Near {
        let half = if style == Style::Traditional {
            0.95
        } else {
            0.55
        };
        facades::steps(b, &w.f, [door - half, door + half], v0, w.ground_at(door));
        s.sidewalk(b, door, walk, &mut rng);
        c.doors.borrow_mut().extend(s.way_out(style, door));
    }
    if s.open && d == c.finest {
        // Light falls out of the window onto the walk.  `Middle` detail has the
        // light too, so that no lamp comes on in front of the bus.
        let m = (u0 + u1) / 2.0;
        let dir = s.f.n * 0.8 - s.f.up * 0.6;
        let (cd, color) = match s.line {
            Line::Drink => (200.0, [1.0, 0.6, 0.3]),
            Line::Food => (500.0, [1.0, 0.74, 0.46]),
            Line::Personal => (700.0, [0.97, 0.97, 0.92]),
            _ if style == Style::Aluminum => (700.0, [1.0, 0.9, 0.76]),
            _ => (700.0, [1.0, 0.82, 0.6]),
        };
        let k = if style == Style::Barred {
            0.4
        } else {
            Rng::at(at.x, at.y).range(0.6, 1.2)
        };
        // Wide windows shine farther.
        let k = k * ((u1 - u0) / 8.0).clamp(0.5, 1.5);
        c.spot(s.f.at(m, s.head - 0.4, -0.2), dir, color, cd * k, 24.0);
    }
}

impl Shop<'_> {
    /// The door at `u`, unless stairs lead there.
    fn way_out(&self, style: Style, u: f32) -> Option<Door> {
        /// Highest floor above the walk: three steps.
        const HIGH: f32 = 0.54;
        /// From the lowest step, or from the wall, to a person's middle.
        const CLEAR: f32 = 0.4;
        let floor = self.r[2];
        let walk = self.w.ground_at(u);
        let drop = floor - walk;
        if drop > HIGH {
            return None;
        }
        let back = match style {
            Style::Traditional => ENTRY + 0.12,
            Style::Barred | Style::Tavern => 0.22,
            _ => 0.1,
        };
        let at = |v: f32, d: f32| self.c.origin + self.f.at(u, v, d).as_dvec3();
        Some(Door {
            sill: at(floor, -back),
            foot: at(walk, facades::stoop(drop) + CLEAR),
            heading: f64::from(self.f.n.y.atan2(self.f.n.x)),
            line: self.line,
            vacant: self.vacant,
        })
    }

    fn near(&self) -> bool {
        self.d == Detail::Near
    }

    fn paint(&self, c: Color) -> Skin {
        Skin::new(self.c.palette.paint, c)
    }

    fn board(&self) -> Skin {
        Skin::new(self.c.palette.satin, self.hue)
    }

    fn far(&self, b: &mut Builder) {
        let [u0, u1, v0, v1] = self.r;
        b.rect(self.wall, &self.f, u0, u1, self.head, v1, 0.0);
        b.rect(self.wall, &self.f, u0, u1, v0, v0 + 0.45, 0.0);
        self.glass(b, &self.f, [u0, u1, v0 + 0.45, self.head], 0.0, DARK, 1);
        if u1 - u0 > 9.0 {
            let n = ((u1 - u0) / 4.2).round();
            for k in 1..n as u32 {
                let u = u0 + (u1 - u0) * k as f32 / n;
                b.rect(
                    self.wall,
                    &self.f,
                    u - 0.21,
                    u + 0.21,
                    v0 + 0.45,
                    self.head,
                    0.03,
                );
            }
        }
    }

    /// Stone or tile around the door of a wide front.
    fn surround(&self, b: &mut Builder, f: &Frame, u: f32, rng: &mut Rng) {
        const WIDE: f32 = 0.5;
        let [u0, u1, v0, _] = self.r;
        if u1 - u0 < 9.0 || !rng.chance(0.7) {
            return;
        }
        let stone = rng.pick(&[
            Skin::new(Surface::Stone.into(), rgb(0xd8c8b4)),
            Skin::new(Surface::Granite.into(), rgb(0x8a8680)),
            Skin::new(Surface::Granite.into(), rgb(0x3c4a48)),
        ]);
        for (a, z) in [(u - 0.5 - WIDE, u - 0.5), (u + 0.5, u + 0.5 + WIDE)] {
            let (a, z) = (a.max(u0), z.min(u1));
            b.bar(stone, f, a, z, v0, self.head, -0.02, 0.09, skip::BACK);
        }
    }

    /// A pane of display window, about 1.9 m per light.
    fn glass(&self, b: &mut Builder, f: &Frame, r: [f32; 4], d: f32, frame: Color, down: u8) {
        if r[1] - r[0] < 0.12 || r[3] - r[2] < 0.12 {
            return;
        }
        let across = panes_across(r[1] - r[0]) as u8;
        let win = Window {
            room: Some(self.room(f)),
            ..Window::new(Glass::Shop, frame, across, down)
        };
        facades::window(b, self.c.palette, f, r, d, &win, self.d);
    }

    /// Light of a small lamp over the door.
    fn porch(&self, at: Vec3) {
        // Down only, or light would shine through the awning onto the wall.
        self.c.spot(at, -Vec3::Z, [1.0, 0.76, 0.48], 60.0, 3.8);
    }

    /// The shop's room, for windows on `f`.
    fn room(&self, f: &Frame) -> [Vec2; 2] {
        let [u0, u1, v0, _] = self.r;
        let r = [u0, u1, v0, self.head];
        let [cell, origin] = palette::shop_room(r, self.line, self.open, self.number);
        let along = (f.o - self.f.o).dot(self.f.r);
        [cell, origin - Vec2::new(along, 0.0)]
    }

    /// Glazed door with rails, a pull, and hours.
    fn door(&self, b: &mut Builder, f: &Frame, u: f32, d: f32, frame: Color, rng: &mut Rng) {
        let v0 = self.r[2];
        let (a, z) = (u - 0.5, u + 0.5);
        self.glass(b, f, [a, z, v0, v0 + 2.15], d, frame, 1);
        self.glass(b, f, [a, z, v0 + 2.15, self.head], d, frame, 1);
        if !self.near() {
            return;
        }
        let s = self.paint(frame);
        b.bar(s, f, a, z, v0, v0 + 0.24, d, d + 0.045, skip::BACK);
        b.bar(s, f, a, a + 0.1, v0, v0 + 2.15, d, d + 0.045, skip::BACK);
        b.bar(s, f, z - 0.1, z, v0, v0 + 2.15, d, d + 0.045, skip::BACK);
        b.pipe(
            self.c.palette.steel,
            &[
                f.at(z - 0.16, v0 + 0.85, d + 0.09),
                f.at(z - 0.16, v0 + 1.25, d + 0.09),
            ],
            0.014,
            5,
        );
        let t = Text::new(Font::Sans, 0.11, rgb(0xe8e4d8));
        let at = [u, self.head.min(v0 + 2.6) - 0.24, d + 0.02];
        self.c
            .palette
            .write_within(b, f, t, at, 0.7, &self.number.to_string());
        if rng.chance(0.7) {
            let t = Text::new(Font::Sans, 0.04, WHITE);
            for (k, s) in ["HOURS", "Mon-Fri 9-7", "Sat 10-6"].iter().enumerate() {
                let at = [u - 0.02, v0 + 1.5 - 0.07 * k as f32, d + 0.01];
                self.c.palette.write_within(b, f, t, at, 0.5, s);
            }
        }
    }

    fn door_at(&self, rng: &mut Rng, half: f32) -> f32 {
        let [u0, u1, ..] = self.r;
        match rng.below(4) {
            0 => u0 + half + 0.55,
            1 => u1 - half - 0.55,
            _ => (u0 + u1) / 2.0,
        }
        .within(u0 + half + 0.5, u1 - half - 0.5)
    }

    fn traditional(&self, b: &mut Builder, rng: &mut Rng) -> f32 {
        let fine = &mut Rng::new(rng.bits());
        let [u0, u1, v0, v1] = self.r;
        let (f, head) = (&self.f, self.head);
        let frame = rng.pick(&[
            rgb(0x5e656a),
            rgb(0x4a3024),
            rgb(0x203a30),
            rgb(0x5c2424),
            rgb(0x22324a),
            rgb(0xcfc8b8),
        ]);
        let post = 0.36;
        let (l, r) = (u0 + post, u1 - post);
        let u = self.door_at(rng, 0.95);
        let wood = self.paint(frame);
        let transom = head - 0.62;
        b.rect(self.wall, f, u0, u1, head, v1, 0.0);
        if self.shines() {
            self.porch(f.at(u, transom - 0.3, -0.55));
        }
        if !self.near() {
            self.piers(b, post);
            b.rect(wood, f, l, r, v0, v0 + 0.55, 0.01);
            self.glass(b, f, [l, r, v0 + 0.55, head], 0.01, frame, 1);
            return u;
        }
        self.piers(b, post);
        facades::reveal(b, f, self.wall, [l, r, v0, head], 0.12);
        for u in [u0, r] {
            // Base and cap of each pilaster.
            let w = post - 0.03;
            let s = self.trim;
            let u = u + 0.015;
            b.bar(s, f, u, u + w, v0, v0 + 0.32, 0.0, 0.05, skip::BACK);
            b.bar(
                s,
                f,
                u,
                u + w,
                head - 0.14,
                head + 0.06,
                0.0,
                0.06,
                skip::BACK,
            );
        }
        let back = f.moved(0.0, 0.0, -0.12);
        let (dl, dr) = (u - 0.95, u + 0.95);
        // Paneled bulkheads and display windows on both sides of the entry.
        for (a, z) in [(l, dl), (dr, r)] {
            if z - a < 0.15 {
                continue;
            }
            b.rect(wood, &back, a, z, v0, v0 + 0.55, 0.0);
            let n = ((z - a) / 0.95).round().max(1.0);
            let each = (z - a) / n;
            for k in 0..n as u32 {
                let p = a + each * k as f32;
                let r = [p + 0.09, p + each - 0.09];
                let s = wood.shaded(0.72);
                b.rect(s, &back, r[0], r[1], v0 + 0.13, v0 + 0.45, 0.004);
                b.rect(
                    wood,
                    &back,
                    r[0] + 0.05,
                    r[1] - 0.05,
                    v0 + 0.18,
                    v0 + 0.4,
                    0.012,
                );
            }
            b.bar(
                wood,
                &back,
                a,
                z,
                v0 + 0.55,
                v0 + 0.6,
                0.0,
                0.05,
                skip::BACK,
            );
            self.display(b, &back, [a, z, v0 + 0.6, transom - 0.06], frame, fine);
        }
        // Transom lights over everything.
        b.bar(
            wood,
            &back,
            l,
            r,
            transom - 0.06,
            transom,
            -0.02,
            0.05,
            skip::ENDS,
        );
        let n = ((r - l) / 0.62).round().clamp(2.0, 24.0) as u8;
        let win = Window {
            room: Some(self.room(&back)),
            ..Window::new(Glass::Shop, frame, n, 1)
        };
        facades::window(
            b,
            self.c.palette,
            &back,
            [l, r, transom, head],
            0.0,
            &win,
            self.d,
        );
        // Entry: splayed windows, a tiled floor, and a lamp in the ceiling.
        for (a, z) in [
            ((dl, 0.0), (u - 0.5, -ENTRY)),
            ((u + 0.5, -ENTRY), (dr, 0.0)),
        ] {
            let (p, q) = (back.at(a.0, 0.0, a.1), back.at(z.0, 0.0, z.1));
            let g = Frame::wall(p, q);
            let len = p.distance(q);
            b.rect(wood, &g, 0.0, len, v0, v0 + 0.58, 0.0);
            b.shaded(170, |b| {
                self.glass(b, &g, [0.0, len, v0 + 0.58, transom], 0.0, frame, 1);
            });
        }
        let inner = back.moved(0.0, 0.0, -ENTRY);
        b.shaded(150, |b| self.door(b, &inner, u, 0.0, frame, fine));
        let tile = Skin::new(Surface::Granite.into(), fine.pick(&[WHITE, rgb(0xd8ccb8)]));
        let trap = |v: f32, up: bool| {
            let q = [
                back.at(dl, v, 0.14),
                back.at(dr, v, 0.14),
                back.at(u + 0.5, v, -ENTRY),
                back.at(u - 0.5, v, -ENTRY),
            ];
            if up { q } else { [q[1], q[0], q[3], q[2]] }
        };
        b.shaded(150, |b| b.quad(tile, trap(v0 + 0.015, true)));
        b.shaded(110, |b| {
            b.quad(self.paint(rgb(0xd8d4c8)), trap(transom - 0.05, false))
        });
        let lamp = shelf_down(&back, u, transom - 0.06);
        b.rect(self.lamp(Lamp::Warm), &lamp, -0.07, 0.07, -0.5, -0.36, 0.0);
        u
    }

    /// Whether a roof or a sign `out` meters from the front stays clear of
    /// buses.
    fn sheltered(&self, out: f32) -> bool {
        let [u0, u1, ..] = self.r;
        let mut ends = [u0, (u0 + u1) / 2.0, u1].into_iter();
        !self.kiosk && ends.all(|u| clear_of_buses(self.c, &self.f, u, out))
    }

    /// Whether the lamps light what stands around.  Every level of detail draws
    /// the shop, but one set of lights serves all.
    fn shines(&self) -> bool {
        self.open && self.d == self.c.finest
    }

    /// A lamp, which is off in closed shops.
    fn lamp(&self, l: Lamp) -> Skin {
        if self.open {
            self.c.palette.lamp(l).into()
        } else {
            self.paint(l.off())
        }
    }

    /// A lamp in a sign.
    fn neon(&self, l: Lamp) -> Skin {
        if self.glows {
            self.c.palette.lamp(l).into()
        } else {
            self.paint(l.off())
        }
    }

    /// Letters of a sign, which may glow.
    fn glowing(&self, t: Text) -> Text {
        if self.glows { t.ink(Ink::Lit) } else { t }
    }

    fn piers(&self, b: &mut Builder, post: f32) {
        let [u0, u1, v0, _] = self.r;
        b.soiled(self.wall, &self.f, [u0, u0 + post, v0, self.head], 0.0);
        b.soiled(self.wall, &self.f, [u1 - post, u1, v0, self.head], 0.0);
    }

    /// Returns where the door is, and what the sign hangs on.
    fn aluminum(&self, b: &mut Builder, rng: &mut Rng) -> (f32, Skin) {
        let fine = &mut Rng::new(rng.bits());
        let [u0, u1, v0, v1] = self.r;
        let (f, head) = (&self.f, self.head);
        let frame = rng.pick(&[
            rgb(0xa9adaf),
            rgb(0xa9adaf),
            rgb(0x8d9193),
            rgb(0x3d3228),
            rgb(0x2a2b2d),
        ]);
        let post = 0.25;
        let (l, r) = (u0 + post, u1 - post);
        let u = self.door_at(rng, 0.5);
        self.piers(b, post);
        let depth = if self.near() { 0.1 } else { -0.01 };
        if self.near() {
            facades::reveal(b, f, self.wall, [l, r, v0, head], depth);
        }
        let back = f.moved(0.0, 0.0, -depth);
        let kick = rng.pick(&[0.3, 0.45, 0.6]);
        let base = rng.pick(&[
            self.wall,
            Skin::new(Surface::Stone.into(), rgb(0xe8dccc)),
            Skin::new(Surface::Granite.into(), rgb(0x9a9088)),
            // Glazed tile.
            Skin::new(self.c.palette.satin, rgb(0x1f4a4c)),
            Skin::new(self.c.palette.satin, rgb(0x6a2420)),
        ]);
        for (a, z) in [(l, u - 0.5), (u + 0.5, r)] {
            if z - a < 0.15 {
                continue;
            }
            b.soiled(base, &back, [a, z, v0, v0 + kick], 0.02);
            self.display(b, &back, [a, z, v0 + kick, head], frame, fine);
        }
        self.door(b, &back, u, 0.0, frame, fine);
        self.surround(b, &back, u, rng);
        // Sign band: the wall, corrugated metal, or porcelain panels.
        let band = match rng.below(3) {
            0 => {
                b.bar(self.wall, f, u0, u1, head, v1, 0.0, 0.12, skip::BACK);
                self.wall
            }
            1 => {
                let s = Skin::new(Surface::MetalPanel.into(), shade(self.hue, 1.1));
                b.bar(s, f, u0 + 0.03, u1 - 0.03, head, v1, 0.0, 0.12, skip::BACK);
                b.rect(self.wall, f, u0, u1, head, v1, 0.0);
                s
            }
            _ => {
                let s = Skin::new(Surface::MetalCorrugated.into(), rgb(0xe4e2da));
                b.bar(s, f, u0 + 0.03, u1 - 0.03, head, v1, 0.0, 0.1, skip::BACK);
                s
            }
        };
        if rng.chance(0.5) && self.sheltered(1.3) {
            // Flat canopy hung from rods, low enough to leave the sign in view.
            let s = self.paint(rng.pick(&[rgb(0xd8d6cc), rgb(0x8f9496), self.hue]));
            let low = (head - 0.3).max(v0 + 2.3);
            let top = low + 0.16;
            b.bar(s, f, u0 + 0.05, u1 - 0.05, low, top, 0.0, 1.25, skip::BACK);
            if self.near() {
                let n = ((u1 - u0) / 3.2).round().max(1.0) as u32;
                // Rods between the ends would run through the sign.
                for u in [u0 + 0.35, u1 - 0.35] {
                    let rod = [f.at(u, top, 1.1), f.at(u, (top + 0.75).min(v1), 0.02)];
                    b.pipe(self.paint(rgb(0x6c7072)), &rod, 0.012, 4);
                }
                let under = shelf_down(f, 0.0, low - 0.005);
                for k in 0..n {
                    let u = u0 + (u1 - u0) * (k as f32 + 0.5) / n as f32;
                    let s = self.lamp(Lamp::Ceiling);
                    b.rect(s, &under, u - 0.09, u + 0.09, 0.55, 0.73, 0.0);
                }
            }
        }
        (u, band)
    }

    fn modern(&self, b: &mut Builder, rng: &mut Rng) -> f32 {
        let fine = &mut Rng::new(rng.bits());
        let [u0, u1, v0, v1] = self.r;
        let f = &self.f;
        let frame = rng.pick(&[rgb(0x1e2022), rgb(0x1e2022), rgb(0x3a3d40), rgb(0x5a3a26)]);
        let post = 0.3;
        let (l, r) = (u0 + post, u1 - post);
        let u = self.door_at(rng, 0.5);
        self.piers(b, post);
        let depth = if self.near() { 0.22 } else { -0.01 };
        if self.near() {
            facades::reveal(b, f, self.wall, [l, r, v0, self.head], depth);
        }
        let back = f.moved(0.0, 0.0, -depth);
        for (a, z) in [(l, u - 0.5), (u + 0.5, r)] {
            if z - a < 0.15 {
                continue;
            }
            b.rect(self.paint(frame), &back, a, z, v0, v0 + 0.12, 0.02);
            self.display(b, &back, [a, z, v0 + 0.12, self.head], frame, fine);
        }
        self.door(b, &back, u, 0.0, frame, fine);
        self.surround(b, &back, u, rng);
        b.rect(self.wall, f, u0, u1, self.head, v1, 0.0);
        // A steel channel over the opening, and a canopy over the door.
        let s = self.paint(frame);
        let h = self.head;
        b.bar(
            s,
            f,
            u0 + 0.05,
            u1 - 0.05,
            h - 0.02,
            h + BEAM,
            0.0,
            0.1,
            skip::BACK,
        );
        if rng.chance(0.6) && self.sheltered(1.3) {
            let k = (u - 1.3).max(u0)..(u + 1.3).min(u1);
            b.bar(s, f, k.start, k.end, h - 0.45, h - 0.33, -0.1, 1.3, 0);
            if self.near() {
                let under = shelf_down(f, u, h - 0.455);
                let lamp = self.lamp(Lamp::Warm);
                b.rect(lamp, &under, -0.9, 0.9, 1.1, 1.13, 0.0);
            }
        }
        u
    }

    fn barred(&self, b: &mut Builder, rng: &mut Rng) -> f32 {
        let fine = &mut Rng::new(rng.bits());
        let [u0, u1, v0, v1] = self.r;
        let (p, f) = (self.c.palette, &self.f);
        let u = self.door_at(rng, 0.5);
        let steel = Fill::Door {
            color: rng.pick(&[
                rgb(0x2c2e30),
                rgb(0x5c2020),
                rgb(0x3c4a54),
                shade(self.hue, 0.8),
            ]),
            light: rng.chance(0.4),
        };
        let mut o = vec![Opening::new(u, 1.0, v0 + 0.02, 2.15, steel)];
        let win = Window {
            recess: 0.12,
            room: Some(self.room(f)),
            ..Window::new(Glass::Shop, rgb(0x6c7072), 2, 1)
        };
        let mut at = u0 + 1.3;
        while at < u1 - 0.9 {
            if (at - u).abs() > 1.6 {
                o.push(Opening::new(at, 1.7, v0 + 1.05, 1.25, Fill::Window(win)));
            }
            at += 2.4;
        }
        facades::punched(b, p, f, self.wall, [u0, u1, v0, v1], &o, self.d);
        if self.d == self.c.finest {
            let at = f.at(u, v0 + 2.6, 0.45);
            self.c.point(at, [1.0, 0.86, 0.66], 45.0, 3.9);
        }
        if !self.near() {
            return u;
        }
        let iron = self.paint(DARK);
        let shutter = fine.chance(0.4);
        for w in o.iter().filter(|w| matches!(w.fill, Fill::Window(_))) {
            if shutter {
                // Housing and tracks of a roll-down shutter.
                let s = self.paint(rgb(0x9da1a0));
                b.bar(
                    s,
                    f,
                    w.u0 - 0.1,
                    w.u1 + 0.1,
                    w.v1,
                    w.v1 + 0.3,
                    0.0,
                    0.28,
                    skip::BACK,
                );
                for u in [w.u0 - 0.06, w.u1 + 0.02] {
                    b.bar(s, f, u, u + 0.05, w.v0, w.v1, 0.0, 0.05, skip::BACK);
                }
            } else {
                let n = ((w.u1 - w.u0) / 0.14) as u32;
                for k in 0..=n {
                    let u = w.u0 + (w.u1 - w.u0) * k as f32 / n as f32;
                    b.bar(
                        iron,
                        f,
                        u - 0.008,
                        u + 0.008,
                        w.v0,
                        w.v1,
                        0.02,
                        0.04,
                        skip::CAPS | skip::BACK,
                    );
                }
                for v in [w.v0 + 0.12, w.v1 - 0.12] {
                    b.bar(
                        iron,
                        f,
                        w.u0,
                        w.u1,
                        v - 0.015,
                        v + 0.015,
                        0.02,
                        0.045,
                        skip::BACK,
                    );
                }
            }
            if fine.chance(0.6) {
                self.posters(
                    b,
                    &f.moved(0.0, 0.0, -0.11),
                    [w.u0, w.u1, w.v0, w.v1],
                    2.0,
                    fine,
                );
            }
        }
        facades::wall_lamp(b, p, f, u, v0 + 2.5, rgb(0x55585a));
        u
    }

    fn tavern(&self, b: &mut Builder, rng: &mut Rng) -> f32 {
        /// Up from the floor to the glass.
        const SILL: f32 = 0.85;
        /// Between windows.
        const PIER: f32 = 0.7;
        let fine = &mut Rng::new(rng.bits());
        let [u0, u1, v0, v1] = self.r;
        let (p, f, head) = (self.c.palette, &self.f, self.head);
        let u = self.door_at(rng, 0.5);
        let trim =
            self.paint(rng.pick(&[rgb(0x26304a), rgb(0x2a2b2d), rgb(0x4a3024), rgb(0x1f3f30)]));
        // The canopy hides the tops of the windows.
        let low = head - FASCIA;
        let color = rng.pick(&[rgb(0x4a3024), DARK, shade(self.hue, 0.8)]);
        let door = if self.line == Line::Drink {
            Fill::Door { color, light: true }
        } else {
            Fill::GlassDoor(DARK)
        };
        let mut o = vec![Opening::new(u, 1.0, v0 + 0.02, 2.05, door)];
        for (a, z) in [(u0 + 0.45, u - 0.75), (u + 0.75, u1 - 0.45)] {
            let n = ((z - a) / 3.4).ceil().max(1.0);
            let each = (z - a + PIER) / n;
            if each - PIER < 0.7 {
                continue;
            }
            for k in 0..n as u32 {
                let wide = each - PIER;
                let win = Window {
                    recess: 0.12,
                    room: Some(self.room(f)),
                    ..Window::new(Glass::Shop, DARK, panes_across(wide) as u8, 1)
                };
                let at = a + each * k as f32 + wide / 2.0;
                let high = low + 0.1 - v0 - SILL;
                o.push(Opening::new(at, wide, v0 + SILL, high, Fill::Window(win)));
            }
        }
        facades::punched(b, p, f, self.wall, [u0, u1, v0, v1], &o, self.d);

        let out = if self.sheltered(1.1) { 0.85 } else { 0.3 };
        let top = (v1 - 0.3).min(head + 1.5);
        let shakes = Skin::new(
            p.shingle,
            rng.pick(&[
                rgb(0xa8362c),
                rgb(0x8a3a2c),
                rgb(0x6e5140),
                rgb(0x55565a),
                rgb(0x3f5f4c),
            ]),
        );
        let (l, r) = (u0 + 0.02, u1 - 0.02);
        let board = [[0.0, low], [out, low], [out, head], [0.12, top]].map(Vec2::from);
        b.sweep(trim, f, [l, r], &board, true);
        let slope = [[out + 0.05, head - 0.02], [0.12, top + 0.03]].map(Vec2::from);
        b.sweep(shakes, f, [l - 0.02, r + 0.02], &slope, false);
        // Piers cut through the shakes, up to the parapet.
        let post = |b: &mut Builder, a: f32, z: f32| {
            b.bar(trim, f, a, z, v0, low, 0.0, 0.14, skip::BACK);
            b.bar(trim, f, a, z, low, v1 + 0.12, -0.05, out + 0.07, 0);
        };
        if u1 - u0 > 6.0 {
            let at = if u > (u0 + u1) / 2.0 {
                u - 0.9
            } else {
                u + 0.62
            };
            post(b, at, at + 0.28);
        }
        let under = shelf_down(f, 0.0, low - 0.005);
        let mut lamps = vec![u];
        lamps.extend(o[1..].iter().map(|w| (w.u0 + w.u1) / 2.0));
        for (k, &u) in lamps.iter().enumerate() {
            if self.near() {
                let d = out * 0.6;
                let lens = [u - 0.08, u + 0.08];
                let lamp = self.lamp(Lamp::Warm);
                b.rect(lamp, &under, lens[0], lens[1], d - 0.08, d + 0.08, 0.0);
            }
            if k == 0 && self.shines() {
                self.porch(f.at(u, low - 0.1, out * 0.6));
            }
        }
        if self.near() {
            for w in &o[1..] {
                self.dressed(b, &f.moved(0.0, 0.0, -0.11), [w.u0, w.u1, w.v0, low], fine);
            }
        }
        u
    }

    /// The name on the board along the edge of a tavern's canopy.
    fn fascia(&self, b: &mut Builder) {
        let [u0, u1, ..] = self.r;
        let out = if self.sheltered(1.1) { 0.85 } else { 0.3 };
        let size = FASCIA * 0.62;
        let t = self.glowing(Text::new(self.font, size, rgb(0xf4ead0)));
        let at = [(u0 + u1) / 2.0, self.head - FASCIA + 0.12, out + 0.012];
        let max = u1 - u0 - 0.8;
        let p = self.c.palette;
        p.write_within(b, &self.f, t, at, max, &self.name);
    }

    /// Display windows between piers, with what hangs in them.
    fn display(&self, b: &mut Builder, f: &Frame, r: [f32; 4], frame: Color, rng: &mut Rng) {
        const MOST: f32 = 5.0;
        /// Meters from pier to pier, about, and across a pier.
        const APART: f32 = 3.8;
        const PIER: f32 = 0.42;
        let [a, z, v0, v1] = r;
        if z - a < MOST {
            self.pane(b, f, r, frame, rng);
            return;
        }
        let n = ((z - a) / APART).ceil() as usize;
        let each = (z - a + PIER) / n as f32;
        let covered = if rng.chance(0.45) { rng.below(n) } else { n };
        for k in 0..n {
            let from = a + each * k as f32;
            let to = from + each - PIER;
            if k > 0 {
                let floor = self.r[2];
                b.bar(
                    self.wall,
                    f,
                    from - PIER,
                    from,
                    floor,
                    v1,
                    -0.02,
                    0.07,
                    skip::BACK,
                );
            }
            if k == covered && !self.vacant {
                self.cover(b, f, [from, to, v0, v1], frame, rng);
            } else {
                self.pane(b, f, [from, to, v0, v1], frame, rng);
            }
        }
    }

    /// A window which the shop has closed with a painted panel.
    fn cover(&self, b: &mut Builder, f: &Frame, r: [f32; 4], frame: Color, rng: &mut Rng) {
        let [a, z, v0, v1] = r;
        b.rect(self.paint(frame), f, a, z, v0, v1, 0.0);
        let sign = rng.chance(0.5);
        let panel = if sign {
            self.board()
        } else {
            Skin::new(
                self.c.palette.satin,
                rng.pick(&[rgb(0xd8d4c8), rgb(0x9c9a92), DARK]),
            )
        };
        b.rect(panel, f, a + 0.06, z - 0.06, v0 + 0.06, v1 - 0.06, 0.008);
        if sign && self.near() && self.repeats() {
            let t = Text::new(self.font, 0.3, self.ink);
            let at = [(a + z) / 2.0, (v0 + v1) / 2.0 - 0.1, 0.012];
            self.c
                .palette
                .write_within(b, f, t, at, (z - a) * 0.8, self.kind);
        }
    }

    /// Whether to write the shop's kind once more: true on the first call only.
    fn repeats(&self) -> bool {
        let mut posted = self.posted.borrow_mut();
        let new = !posted.contains(&self.kind);
        posted.push(self.kind);
        new
    }

    fn pane(&self, b: &mut Builder, f: &Frame, r: [f32; 4], frame: Color, rng: &mut Rng) {
        self.glass(b, f, r, 0.0, frame, 1);
        if self.near() && r[1] - r[0] >= 0.9 {
            self.dressed(b, f, r, rng);
        }
    }

    /// What hangs in a window.
    fn dressed(&self, b: &mut Builder, f: &Frame, r: [f32; 4], rng: &mut Rng) {
        let p = self.c.palette;
        let [a, z, v0, v1] = r;
        let m = (a + z) / 2.0;
        let wide = z - a - 0.3;
        if self.vacant {
            // Kraft paper, and the agent's sign.
            let paper = Skin::new(
                Surface::Plaster.into(),
                rng.pick(&[rgb(0xb09470), rgb(0xd8d4c8)]),
            );
            let n = (wide / 0.9).round().max(1.0) as u32;
            for k in 0..n {
                let u = a + 0.08 + (z - a - 0.16) * k as f32 / n as f32;
                let w = (z - a - 0.16) / n as f32;
                let low = v0 + 0.06 + rng.range(0.0, 0.12);
                let s = paper.shaded(rng.range(0.85, 1.0));
                b.rect(s, f, u, u + w - 0.01, low, v1 - 0.06, 0.006);
            }
            if rng.chance(0.7) {
                let (v, w) = ((v0 + v1) / 2.0, wide.min(1.3) / 2.0);
                b.rect(
                    self.paint(rgb(0xf2f0e8)),
                    f,
                    m - w,
                    m + w,
                    v - 0.4,
                    v + 0.4,
                    0.012,
                );
                let t = Text::new(Font::Poster, 0.28, rgb(0xb02020));
                p.write_within(b, f, t, [m, v + 0.02, 0.013], w * 1.8, "FOR LEASE");
                let t = Text::new(Font::Sans, 0.12, DARK);
                p.write_within(b, f, t, [m, v - 0.26, 0.013], w * 1.7, "303-555-0142");
            }
            return;
        }
        // Lettering across the glass.
        if rng.chance(0.4) && wide > 1.2 {
            let t = Text::new(self.font, 0.17, rng.pick(&[WHITE, rgb(0xe8c860)]));
            if self.repeats() {
                let at = [m, v0 + (v1 - v0) * 0.62, 0.006];
                p.write_within(b, f, t, at, wide * 0.8, self.kind);
            }
        }
        let neon = matches!(self.line, Line::Drink | Line::Corner | Line::Food);
        if rng.chance(if neon { 0.7 } else { 0.25 }) {
            let words: &[&str] = match self.line {
                Line::Drink => &["Open", "Cold Beer", "Cocktails", "Open Late"],
                Line::Corner => &["Open", "ATM", "Lotto", "Cash", "Open 24 Hrs"],
                _ => &["Open", "Open", "Take Out", "Eat"],
            };
            let color = rng.pick(&[
                rgb(0xff4632),
                rgb(0xff4632),
                rgb(0x46a0ff),
                rgb(0x50ff8c),
                rgb(0xff64c8),
                rgb(0xffb43c),
            ]);
            let u = rng.range(a + 0.5, z - 0.5).within(a + 0.4, z - 0.4);
            let t = Text::new(Font::Script, 0.2, color).ink(Ink::Lit);
            let says = rng.pick(words);
            if self.open {
                p.write_within(b, f, t, [u, v1 - 0.5, 0.006], wide.min(1.2), says);
            }
        }
        let messy = match self.line {
            Line::Corner => 0.95,
            _ => 0.65,
        };
        if rng.chance(messy) {
            self.posters(b, f, r, panes_across(z - a), rng);
        }
    }

    /// Paper and vinyl signs taped to the glass.
    fn posters(
        &self,
        b: &mut Builder,
        f: &Frame,
        [a, z, v0, v1]: [f32; 4],
        panes: f32,
        rng: &mut Rng,
    ) {
        let words: &[&'static str] = match self.line {
            Line::Corner => &[
                "ATM INSIDE",
                "WE BUY GOLD",
                "EBT",
                "LOTTERY",
                "COLD DRINKS",
                "MONEY ORDERS",
                "NO LOITERING",
                "OPEN LATE",
                "BIENVENIDOS",
            ],
            Line::Drink => &[
                "HAPPY HOUR 3-6",
                "LIVE MUSIC FRI",
                "COLD BEER",
                "TRIVIA TUE",
                "21+",
            ],
            Line::Food => &[
                "DAILY SPECIALS",
                "TAKE OUT",
                "NOW HIRING",
                "HAPPY HOUR",
                "MENUDO SAT",
            ],
            Line::Personal => &["WALK-INS WELCOME", "GIFT CARDS", "BY APPT", "NOW HIRING"],
            Line::Goods => &["SALE", "NEW ARRIVALS", "50% OFF", "CLEARANCE", "GIFT CARDS"],
        };
        let pane = (z - a) / panes;
        let mut u = a + 0.15;
        let row = v0 + rng.range(0.15, 0.4).min((v1 - v0) * 0.2);
        let mut posted = self.posted.borrow_mut();
        while u < z - 0.6 {
            // A poster which crossed a bar between panes would lose letters.
            let bar = pane - (u - a) % pane;
            if bar < 0.5 {
                u += bar + 0.08;
                continue;
            }
            let w = rng.range(0.4, 0.85).min(z - 0.15 - u).min(bar - 0.08);
            let h = rng.range(0.4, 0.9).min(v1 - row - 0.4);
            let new: Vec<_> = words
                .iter()
                .copied()
                .filter(|w| !posted.contains(w))
                .collect();
            if h > 0.2 && !new.is_empty() && rng.chance(0.6) {
                let says = rng.pick(&new);
                posted.push(says);
                let bg = rng.pick(&[
                    rgb(0xf4f2ea),
                    rgb(0xf0d030),
                    rgb(0xc02a22),
                    rgb(0x2050a0),
                    rgb(0xf4f2ea),
                    rgb(0x1c1d20),
                ]);
                let light = bg[0] as u32 + bg[1] as u32 + bg[2] as u32 > 430;
                let ink = if light { rgb(0xa01c1c) } else { WHITE };
                b.rect(self.paint(bg), f, u, u + w, row, row + h, 0.007);
                let t = Text::new(Font::Poster, (h * 0.28).min(0.2), ink);
                let at = [u + w / 2.0, row + h * 0.45, 0.008];
                self.c.palette.write_within(b, f, t, at, w * 0.78, says);
            }
            u += w + rng.range(0.1, 0.7);
        }
    }

    fn signs(&self, b: &mut Builder, style: Style, door: f32, back: Skin, rng: &mut Rng) {
        let [u0, u1, _, v1] = self.r;
        let (p, f, head) = (self.c.palette, &self.f, self.head);
        let near = self.near();
        let whole = v1 - head;
        let v1 = (v1 - self.eaves).max(head + 0.3);
        let band = v1 - head;
        let tavern = style == Style::Tavern;
        let blade = tavern || self.landmark || Rng::new(self.number.into()).chance(0.4);
        // From the street, a blade sign hides the wall behind.
        let clear = if blade && u1 - u0 > 5.0 { 0.9 } else { 0.0 };
        let (l, r) = (u0 + 0.3 + clear, u1 - 0.3);
        let (m, width) = ((l + r) / 2.0, r - l);
        let size = (whole * 0.42).min(band * 0.7).clamp(0.16, 0.5);
        let v = head + (band - size) / 2.0;
        // How far the front stands out behind the sign.
        let out = match style {
            Style::Barred | Style::Traditional => 0.0,
            Style::Modern if v - size * 0.45 > head + BEAM => 0.0,
            Style::Modern | Style::Aluminum => 0.125,
            Style::Tavern => 0.0,
        };
        if self.vacant {
            // The ghost of the last tenant's sign.
            if near {
                let s = self.wall.shaded(1.12);
                let v = head + band * 0.25;
                b.rect(
                    s,
                    f,
                    m - width * 0.35,
                    m + width * 0.35,
                    v,
                    v + band * 0.45,
                    out + 0.01,
                );
            }
            return;
        }
        // `rng` differs between levels of detail by the time of the last sign.
        let mast = &mut Rng::new(rng.bits());
        if tavern {
            self.fascia(b);
            self.hang(b, style, mast);
            return;
        }
        let write = |b: &mut Builder, t: Text, at: [f32; 3], max: f32, s: &str| {
            p.write_within(b, f, t, at, max, s);
        };
        let lit = matches!(self.line, Line::Corner | Line::Drink);
        let awning = style != Style::Barred
            && rng.chance(match style {
                Style::Traditional => self.awnings,
                Style::Modern => self.awnings * 0.3,
                _ => self.awnings * 0.6,
            });
        match rng.below(10) {
            // Letters painted on the wall.
            n if matches!(n, 4 | 8) && style == Style::Traditional
                || (2..=4).contains(&n) && style == Style::Barred =>
            {
                let ink = clearest(self.wall);
                let size = size * 1.2;
                let mut paint = |c: Color, by: f32| {
                    let t = Text::new(self.font, size, aged(c, self.age));
                    let at = [m + by, v - by, 0.0];
                    write(b, t.worn(self.wall.mat), at, width - 0.4, &self.name);
                };
                // Painters often add a shadow, which sets letters off.
                if ink != DARK && (self.number / 2).is_multiple_of(3) {
                    paint(rgb(0x1c2226), size * 0.08);
                }
                paint(if ink == DARK { ink } else { rgb(0xe2e6de) }, 0.0);
                if self.open {
                    let half = p.text_width(self.font, size, &self.name).min(width - 0.4) / 2.0;
                    self.goosenecks(b, [m - half, m + half], (v + size * 1.45).min(v1));
                }
            }
            // Painted board under gooseneck lamps.
            0..=3 if !lit => {
                let (a, z) = ((v - size * 0.45).max(head), (v + size * 1.45).min(v1));
                b.bar(self.board(), f, l, r, a, z, 0.0, out + 0.03, skip::BACK);
                write(
                    b,
                    Text::new(self.font, size, self.ink),
                    [m, v, out + 0.03],
                    width - 0.4,
                    &self.name,
                );
                self.goosenecks(b, [l, r], z);
            }
            // Cabinet lit from inside.
            5..=7 if lit || style == Style::Aluminum => {
                let lamp = rng.pick(&[
                    Lamp::PanelWhite,
                    Lamp::PanelWhite,
                    Lamp::PanelRed,
                    Lamp::PanelYellow,
                    Lamp::PanelBlue,
                ]);
                let ink = match lamp {
                    Lamp::PanelWhite => rng.pick(&[rgb(0xb01c1c), rgb(0x1c3a7a), DARK]),
                    Lamp::PanelYellow => rgb(0xa01818),
                    _ => WHITE,
                };
                let (a, z) = (
                    (v - size * 0.4).max(head + 0.02),
                    (v + size * 1.4).min(v1 - 0.02),
                );
                let (l, r) = (l + 0.2, r - 0.2);
                let case = self.paint(rgb(0x55585a));
                b.bar(case, f, l, r, a, z, 0.0, 0.3, skip::BACK | skip::FRONT);
                b.rect(
                    self.neon(lamp),
                    f,
                    l + 0.03,
                    r - 0.03,
                    a + 0.03,
                    z - 0.03,
                    0.29,
                );
                write(
                    b,
                    self.glowing(Text::new(self.font, size, ink)),
                    [m, v, 0.29],
                    width - 0.8,
                    &self.name,
                );
                if self.glows && self.d == self.c.finest {
                    let color = match lamp {
                        Lamp::PanelRed => [1.0, 0.25, 0.16],
                        Lamp::PanelYellow => [1.0, 0.74, 0.24],
                        Lamp::PanelBlue => [0.24, 0.48, 1.0],
                        _ => [1.0, 0.96, 0.88],
                    };
                    let at = f.at(m, (a + z) / 2.0, 1.1);
                    self.c.point(at, color, 35.0, 8.0);
                    self.c.wash(at, f.n, color, 35.0);
                }
            }
            // Separate letters, lit after dark.
            _ => {
                let dull = self.hue[0].max(self.hue[1]).max(self.hue[2]) < 0x60;
                let t = if dull {
                    clearest(back)
                } else {
                    readable(self.hue, back)
                };
                if near {
                    let shadow = Text::new(self.font, size, WHITE).ink(Ink::Shadow);
                    write(b, shadow, [m, v, out], width - 0.4, &self.name);
                    // Edges of letters which stand off the wall.
                    for k in 1..4 {
                        let t = Text::new(self.font, size, shade(t, 0.45));
                        let at = [m, v, out + 0.015 * k as f32];
                        write(b, t, at, width - 0.4, &self.name);
                    }
                }
                write(
                    b,
                    self.glowing(Text::new(self.font, size, t)),
                    [m, v, out + 0.06],
                    width - 0.4,
                    &self.name,
                );
            }
        }
        if awning && self.sheltered(1.3) {
            let c0 = rng.pick(&[
                rgb(0x274b3a),
                rgb(0x7b2a2a),
                rgb(0x2b3d5e),
                rgb(0x2d2d2f),
                rgb(0x2d2d2f),
                rgb(0xb8a27a),
            ]);
            let c1 = if rng.chance(0.25) { rgb(0xe8e2d4) } else { c0 };
            // Over the windows, or only over the door.
            let u = if rng.chance(0.7) {
                [l - clear, r]
            } else {
                [(door - 1.2).max(l - clear), (door + 1.2).min(r)]
            };
            let high = [head - 0.55, head + 0.1];
            if c0 == c1 && rng.chance(0.4) {
                facades::round_awning(b, f, u, high, 1.15, c0);
            } else {
                facades::awning(b, f, u, high, 1.15, [c0, c1]);
            }
            let at = door.within(u[0] + 0.4, u[1] - 0.4);
            if near && self.open {
                let lens = shelf_down(f, at, head - 0.12);
                b.rect(self.lamp(Lamp::Warm), &lens, -0.3, 0.3, 0.12, 0.18, 0.0);
            }
            if self.shines() {
                self.porch(f.at(at, head - 0.3, 0.3));
            }
            if near && c0 == c1 && rng.chance(0.7) && self.repeats() {
                let ink = if c0 == rgb(0xb8a27a) {
                    DARK
                } else {
                    rgb(0xf0ebdc)
                };
                let t = Text::new(Font::Sans, 0.13, ink);
                let words = self.kind.to_uppercase();
                p.write_within(
                    b,
                    f,
                    t,
                    [(u[0] + u[1]) / 2.0, head - 0.49, 1.15],
                    u[1] - u[0] - 0.2,
                    &words,
                );
            }
        }
        if blade {
            self.hang(b, style, mast);
        }
    }

    /// A sign across the walk: small, or tall on a landmark.
    fn hang(&self, b: &mut Builder, style: Style, rng: &mut Rng) {
        let stacks = matches!(self.line, Line::Drink | Line::Corner | Line::Food);
        if self.landmark && self.sheltered(1.9) {
            if style == Style::Modern || stacks && rng.chance(0.4) {
                self.stacked(b, rng);
            } else {
                self.shaped(b, rng);
            }
        } else if self.near() && self.sheltered(1.0) {
            self.blade(b);
        }
    }

    fn goosenecks(&self, b: &mut Builder, [l, r]: [f32; 2], v: f32) {
        let f = &self.f;
        let n = ((r - l) / 2.4).round().max(1.0) as u32;
        let black = self.paint(DARK);
        let clear = self.sheltered(0.7);
        for k in 0..n {
            let u = l + (r - l) * (k as f32 + 0.5) / n as f32;
            let v = v + 0.12;
            if self.shines() {
                // Farther out than the lamp, to spread light between lamps.
                let at = f.at(u, v, 0.9);
                let warm = [1.0, 0.76, 0.48];
                self.c.spot(at, -f.up * 0.6 - f.n * 0.8, warm, 140.0, 3.2);
            }
            if !self.near() || !clear {
                continue;
            }
            let arm = [
                f.at(u, v, 0.02),
                f.at(u, v + 0.18, 0.3),
                f.at(u, v + 0.02, 0.6),
            ];
            b.pipe(black, &arm, 0.014, 4);
            b.tube(
                black,
                f.at(u, v - 0.1, 0.6),
                f.at(u, v + 0.04, 0.6),
                0.12,
                0.04,
                8,
                false,
            );
            let lens = shelf_down(f, u, v - 0.09);
            b.rect(self.lamp(Lamp::Warm), &lens, -0.06, 0.06, 0.54, 0.66, 0.0);
        }
    }

    /// Sign on a bracket, which faces along the walk.
    /// Where a sign hangs, at `v` and `out` meters from the wall, seen from the
    /// left.
    fn across(&self, v: f32, out: f32) -> Frame {
        let f = &self.f;
        Frame {
            o: f.at(self.r[0] + 0.22, v, out),
            r: -f.n,
            up: f.up,
            n: f.r,
        }
    }

    /// Stacked neon letters, above the sign of the shop next door.
    fn stacked(&self, b: &mut Builder, rng: &mut Rng) {
        let p = self.c.palette;
        let word = names::blade(self.kind);
        let n = word.chars().count() as f32;
        let (h, w) = (n * 0.36 + 0.3, 0.62);
        let g = self.across(self.head + rng.pick(&[0.25, 0.6, 1.0]), 0.62);
        for v in [0.2, h - 0.2] {
            b.bar(
                self.paint(DARK),
                &g,
                0.25,
                0.62,
                v - 0.03,
                v + 0.03,
                -0.03,
                0.03,
                0,
            );
        }
        let ink = rng.pick(&[rgb(0xff5038), rgb(0xffe8b0), rgb(0x60ff9c), rgb(0xffb43c)]);
        // Letters that glow at night are pale by day.
        let dark = 4.0 * contrast(WHITE, self.paint(ink));
        // A low sun on glossier paint would hide the letters.
        let mut board = Skin::new(p.matte, self.hue);
        while contrast(WHITE, board) < dark {
            board = board.shaded(0.8);
        }
        b.bar(board, &g, -w / 2.0, w / 2.0, 0.0, h, -0.11, 0.11, 0);
        if !self.near() {
            return;
        }
        for s in [g, g.flipped()] {
            let t = self.glowing(Text::new(Font::Poster, 0.27, ink));
            for (k, c) in word.chars().enumerate() {
                let v = h - 0.42 - 0.36 * k as f32;
                p.write(b, &s, t, [0.0, v, 0.11], c.encode_utf8(&mut [0; 4]));
            }
        }
    }

    /// A small painted board on an arm.
    fn blade(&self, b: &mut Builder) {
        let (p, f) = (self.c.palette, &self.f);
        let [u0, _, _, v1] = self.r;
        let u = u0 + 0.22;
        let v = (self.head + 0.05).min(v1 - 0.6);
        b.bar(
            self.paint(DARK),
            f,
            u - 0.02,
            u + 0.02,
            v + 0.64,
            v + 0.68,
            0.0,
            1.0,
            0,
        );
        let g = self.across(v, 0.55);
        b.bar(self.board(), &g, -0.4, 0.4, 0.0, 0.6, -0.03, 0.03, 0);
        // Fills the board's width, or the height with a short word.
        let size = (0.62 / p.text_width(self.font, 1.0, self.kind)).clamp(0.1, 0.34);
        for s in [g, g.flipped()] {
            let t = Text::new(self.font, size, self.ink);
            p.write_within(b, &s, t, [0.0, 0.3 - size / 2.0, 0.03], 0.7, self.kind);
        }
    }

    /// Neon sign of the 1950s on a mast over the walk: two plates of different
    /// shapes, and an arrow toward the door.
    fn shaped(&self, b: &mut Builder, rng: &mut Rng) {
        let p = self.c.palette;
        let [u0, ..] = self.r;
        let foot = self.head + 0.1;
        let lift = rng.pick(&[0.0, 0.5, 1.1]);
        // `u` runs along the plates, toward the wall.
        let g = Frame {
            o: self.f.at(u0 + 0.35, foot, 0.98),
            r: -self.f.n,
            up: self.f.up,
            n: self.f.r,
        };
        let arm = self.paint(DARK);
        b.bar(arm, &g, 0.5, 0.62, -0.2, 2.1 + lift, -0.06, 0.06, 0);
        for v in [0.0, 0.75 + lift] {
            b.bar(arm, &g, 0.62, 0.98, v, v + 0.06, -0.03, 0.03, 0);
        }
        let oval = |w: f32, h: f32, power: f32| -> Vec<Vec2> {
            let bend = |x: f32| x.signum() * x.abs().powf(power);
            let turn = |k: u32| Vec2::from_angle(std::f32::consts::TAU * k as f32 / 16.0);
            let at = |a: Vec2| Vec2::new(bend(a.x) * w / 2.0, bend(a.y) * h / 2.0);
            (0..16).map(|k| at(turn(k))).collect()
        };
        let lens = |w: f32, h: f32| -> Vec<Vec2> {
            let edge = |k: i32, side: f32| {
                let x = k as f32 / 4.0;
                Vec2::new(-x * w, (1.0 - x * x) * h) * side / 2.0
            };
            let low = (-4..4).map(|k| edge(k, -1.0));
            low.chain((-4..4).map(|k| edge(k, 1.0))).collect()
        };
        let color = |rng: &mut Rng| {
            rng.pick(&[
                rgb(0xe8c526),
                rgb(0xd8a0a4),
                rgb(0xb3281e),
                rgb(0x2a6f86),
                rgb(0xe9e2cf),
                rgb(0x25364f),
            ])
        };
        // A ball, a lens, an oval, a cushion, or a kite.
        let kite = [(-1.0, 0.05), (0.0, -0.41), (1.0, 0.05), (0.0, 0.55)].map(Vec2::from);
        let ball = rng.chance(0.3);
        let shapes = [
            lens(1.7, 0.78),
            oval(1.55, 0.7, 1.0),
            oval(1.4, 0.66, 0.5),
            kite.to_vec(),
        ];
        let top = if ball {
            &oval(1.3, 1.3, 1.0)
        } else {
            &shapes[rng.below(4)]
        };
        let low = &shapes[rng.below(3)];
        let first = color(rng);
        let mut second = color(rng);
        while second == first {
            second = color(rng);
        }
        let word = names::blade(self.kind);
        let name = self.name.split(' ').next().unwrap_or(&self.name);
        let high = lift + if ball { 2.0 } else { 1.72 };
        let plates = [
            (top, 1.0, high, first, name.to_uppercase()),
            (low, 0.88, 0.95 + lift, second, word),
        ];
        for (shape, k, v, color, says) in plates {
            let at = |by: f32| -> Vec<Vec2> {
                let move_to = Vec2::new(-0.02, v);
                shape.iter().map(|q| *q * k * by + move_to).collect()
            };
            // A tube of neon around the edge.
            plate(b, self.neon(Lamp::PanelRed), &g, &at(1.05), [-0.05, 0.05]);
            plate(b, Skin::new(p.satin, color), &g, &at(1.0), [-0.09, 0.09]);
            if !self.near() {
                continue;
            }
            let light = color[0] as u32 + color[1] as u32 + color[2] as u32 > 430;
            let ink = if light { DARK } else { rgb(0xfff0d0) };
            let t = self.glowing(Text::new(Font::Poster, 0.32 * k, ink));
            for s in [g, g.flipped()] {
                let u = if s.r == g.r { -0.02 } else { 0.02 };
                p.write_within(b, &s, t, [u, v - 0.115 * k, 0.095], 1.12 * k, &says);
            }
        }
        // The arrow points down, toward the door.
        let shaft = self.paint(shade(second, 0.6));
        b.bar(shaft, &g, -0.13, 0.13, 0.22, 0.7 + lift, -0.05, 0.05, 0);
        let tip = [(-0.32, 0.24), (0.0, -0.12), (0.32, 0.24)].map(Vec2::from);
        plate(b, shaft, &g, &tip, [-0.05, 0.05]);
        if self.glows && self.d == self.c.finest {
            let [red, green, blue, _] = first.map(|c| (c as f32 / 255.0).powf(2.2).max(0.05));
            let at = g.at(0.0, 0.9, 0.5);
            self.c.point(at, [red, green, blue], 40.0, 8.0);
            self.c.wash(at, self.f.n, [red, green, blue], 40.0);
        }
    }

    /// A planted bed along the wall, on the longer side of the door.
    fn bed(&self, b: &mut Builder, door: f32, rng: &mut Rng) {
        /// Meters from the wall to the outer edge, and across the edge.
        const DEEP: f32 = 0.75;
        const EDGE: f32 = 0.1;
        /// From the middle of the door, for people and for pots.
        const CLEAR: f32 = 1.9;
        let [u0, u1, ..] = self.r;
        let sides = [[u0 + 0.4, door - CLEAR], [door + CLEAR, u1 - 0.4]];
        let [a, z] = if sides[0][1] - sides[0][0] > sides[1][1] - sides[1][0] {
            sides[0]
        } else {
            sides[1]
        };
        if z - a < 1.6 {
            return;
        }
        let z = z.min(a + 6.0);
        let f = &self.f;
        let ground = [a, z].map(|u| self.w.ground_at(u));
        let (low, high) = (ground[0].min(ground[1]), ground[0].max(ground[1]));
        let top = high + rng.range(0.25, 0.42);
        let edge = rng.pick(&[
            Skin::from(Surface::BrickRed),
            Skin::from(Surface::ConcreteWall),
            self.paint(rgb(0x4a3626)),
        ]);
        b.bar(edge, f, a, z, low - 0.05, top, DEEP - EDGE, DEEP, 0);
        for u in [a, z - EDGE] {
            b.bar(
                edge,
                f,
                u,
                u + EDGE,
                low - 0.05,
                top,
                0.0,
                DEEP - EDGE,
                skip::BACK,
            );
        }
        let soil = f.shelf((a + z) / 2.0, top - 0.06, DEEP / 2.0);
        let half = [(z - a) / 2.0, DEEP / 2.0];
        b.rect(
            Skin::from(Surface::Mulch),
            &soil,
            -half[0],
            half[0],
            -half[1],
            half[1],
            0.0,
        );
        let count = ((z - a) * 14.0) as u32;
        let r = [a + 0.2, z - 0.2, 0.15, DEEP - 0.2];
        self.stalks(b, r, top - 0.07, count, rng);
    }

    /// A bench by the wall, on the side of the door with less room.
    fn bench(&self, b: &mut Builder, door: f32, rng: &mut Rng) {
        const HALF: f32 = 0.8;
        let [u0, u1, ..] = self.r;
        let left = door - u0 < u1 - door;
        let (a, z) = if left {
            (u0 + 0.3, door - 1.6)
        } else {
            (door + 1.6, u1 - 0.3)
        };
        if z - a < 2.0 * HALF {
            return;
        }
        let f = &self.f;
        let u = (a + z) / 2.0;
        let v = self.w.ground_at(u);
        let wood = self.paint(rng.pick(&[rgb(0x7a5a3c), rgb(0x8c8478), rgb(0x3f5a48)]));
        for d in [0.24, 0.38, 0.52] {
            b.bar(
                wood,
                f,
                u - HALF,
                u + HALF,
                v + 0.42,
                v + 0.455,
                d,
                d + 0.12,
                0,
            );
        }
        for up in [0.56, 0.7] {
            b.bar(
                wood,
                f,
                u - HALF,
                u + HALF,
                v + up,
                v + up + 0.11,
                0.17,
                0.2,
                0,
            );
        }
        let iron = self.paint(DARK);
        for u in [u - HALF + 0.12, u + HALF - 0.17] {
            b.bar(iron, f, u, u + 0.05, v, v + 0.42, 0.54, 0.6, 0);
            b.bar(iron, f, u, u + 0.05, v, v + 0.82, 0.14, 0.17, 0);
            b.bar(iron, f, u, u + 0.05, v + 0.38, v + 0.42, 0.17, 0.6, 0);
        }
    }

    /// Tufts of ornamental grass in a rectangle of the walk: along the wall,
    /// and out from the wall.
    fn stalks(&self, b: &mut Builder, r: [f32; 4], v: f32, count: u32, rng: &mut Rng) {
        const EACH: u32 = 7;
        let [u0, u1, d0, d1] = r;
        let mut root = (0.0, 0.0, 0.0);
        for k in 0..count {
            if k % EACH == 0 {
                root = (rng.range(u0, u1), rng.range(d0, d1), rng.range(0.22, 0.5));
            }
            let (u, d, tall) = root;
            let lean = [rng.range(-0.14, 0.14), rng.range(-0.1, 0.12)];
            let from = self.f.at(u + lean[0] * 0.3, v, d + lean[1] * 0.3);
            let tip = v + tall * rng.range(0.7, 1.0);
            let tip = self.f.at(u + lean[0], tip, d + lean[1]);
            let c = rng.pick(&[rgb(0xa8976c), rgb(0x8c8a56), rgb(0x66743e), rgb(0xb7a57c)]);
            b.tube(self.paint(c), from, tip, 0.011, 0.003, 3, false);
        }
    }

    /// Loose things beside the door.
    fn sidewalk(&self, b: &mut Builder, door: f32, walk: f32, rng: &mut Rng) {
        let [u0, u1, ..] = self.r;
        let (p, f) = (self.c.palette, &self.f);
        if self.vacant || walk < 3.2 {
            return;
        }
        let trendy = matches!(self.line, Line::Food | Line::Goods | Line::Personal);
        let wide = walk > 7.0 && u1 - u0 > 8.0;
        if walk > 4.5 && rng.chance(if wide { 0.8 } else { 0.4 }) {
            self.bed(b, door, rng);
        }
        if wide && rng.chance(0.6) {
            self.bench(b, door, rng);
        }
        if rng.chance(if trendy { 0.5 } else { 0.15 }) {
            // Planters on both sides.
            let pot = Skin::new(
                Surface::ConcretePanel.into(),
                rng.pick(&[WHITE, rgb(0x6a6c6c), rgb(0xc89070)]),
            );
            for u in [door - 1.25, door + 1.25] {
                if u < u0 + 0.3 || u > u1 - 0.3 {
                    continue;
                }
                let v = self.w.ground_at(u);
                b.tube(
                    pot,
                    f.at(u, v - 0.05, 0.4),
                    f.at(u, v + 0.5, 0.4),
                    0.2,
                    0.26,
                    8,
                    false,
                );
                let soil = f.shelf(u, v + 0.46, 0.4);
                b.rect(Skin::from(Surface::Mulch), &soil, -0.2, 0.2, -0.2, 0.2, 0.0);
                self.stalks(b, [u - 0.14, u + 0.14, 0.26, 0.54], v + 0.45, 14, rng);
            }
        }
        if trendy && rng.chance(0.3) {
            // Sandwich board, seen from up and down the walk.
            let u = (door + 1.9).min(u1 - 0.4);
            let wood = self.paint(rgb(0x5a3c28));
            let board = self.paint(rgb(0x24282a));
            for lean in [1.0, -1.0f32] {
                let o = f.at(u + 0.22 * lean, self.w.ground_at(u), 1.0);
                let up = (f.up * 0.95 - f.r * 0.22 * lean).normalize();
                let g = Frame {
                    o,
                    r: -f.n * lean,
                    up,
                    n: (-f.n * lean).cross(up),
                };
                b.bar(wood, &g, -0.3, 0.3, 0.0, 0.95, -0.02, 0.0, 0);
                b.rect(board, &g, -0.25, 0.25, 0.15, 0.9, 0.004);
                let t = Text::new(Font::Script, 0.1, WHITE).align(Align::Center);
                for (k, s) in [self.kind, "today", "10-6"].iter().enumerate() {
                    let at = [0.0, 0.7 - 0.18 * k as f32, 0.005];
                    p.write_within(b, &g, t, at, 0.44, s);
                }
            }
        }
    }
}
