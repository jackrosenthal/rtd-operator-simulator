//! Walls: window grids, single openings, storefronts, and trim.
//!
//! [`grid`] draws a whole elevation from full-height piers and full-width
//! spandrels in front of one glass plane, so the cost grows with bays plus
//! floors, not bays times floors.  [`punched`] cuts individual openings, for
//! houses, gables, and ground floors.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use crate::kit::{Builder, Color, Frame, Rng, Skin, Within, rgb, shade, skip};
use crate::palette::{Glass, Lamp, Palette, SHOP_ROOM};

/// Distance bands that builders draw differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Detail {
    /// Within a block: reveals, frames, sills, and trim.
    Near,
    /// Flat windows and the large trim.
    Middle,
    /// The shape and the rhythm of the windows.
    Far,
}

#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub wall: Skin,
    /// Piers between bays; the wall's skin unless they differ.
    pub pier_skin: Skin,
    pub frame: Color,
    pub glass: Glass,
    /// Target bay width; adjusted to fit the wall.
    pub bay: f32,
    pub story: f32,
    /// Width of wall between windows.
    pub pier: f32,
    /// Extra solid width at the ends of the wall.
    pub corner: f32,
    /// Height of the window bottom above the floor.
    pub sill: f32,
    /// Window height; the rest of the story is spandrel.
    pub window: f32,
    /// Depth of the glass behind the piers.
    pub recess: f32,
    /// Depth of the spandrels behind the piers.
    pub spandrel_in: f32,
    /// Vertical divisions of each window, and a horizontal bar when set.
    pub lights: u8,
    pub rail: bool,
    /// Sill and lintel stones on every window.
    pub sills: Option<Skin>,
    pub lintels: Option<Skin>,
}

impl Grid {
    pub fn new(wall: Skin, bay: f32, story: f32) -> Self {
        Self {
            wall,
            pier_skin: wall,
            frame: rgb(0x2e2f31),
            glass: Glass::Home,
            bay,
            story,
            pier: bay * 0.5,
            corner: 0.4,
            sill: 0.8,
            window: story * 0.55,
            recess: 0.16,
            spandrel_in: 0.02,
            lights: 1,
            rail: true,
            sills: None,
            lintels: None,
        }
    }

    /// Middle of the bay nearest to `u` on a wall `len` meters long.
    pub fn center(&self, len: f32, u: f32) -> f32 {
        let usable = len - 2.0 * self.corner;
        let bays = (usable / self.bay).round();
        if bays < 1.0 {
            return u;
        }
        let bay = usable / bays;
        let i = ((u - self.corner) / bay - 0.5).round();
        self.corner + (i.clamp(0.0, bays - 1.0) + 0.5) * bay
    }
}

/// Stretch of a wall's texture which brings joints `spacing` meters apart to
/// the edges of cells of `size`, unless the stretch would show.
fn fit(spacing: f32, size: f32) -> Option<f32> {
    if spacing <= 0.0 {
        return None;
    }
    let cells = (spacing / size).round().max(1.0);
    let parts = (cells * size / spacing).round().max(1.0);
    let k = parts * spacing / (cells * size);
    (0.65..1.4).contains(&k).then_some(k)
}

/// Draws `floors` stories of windows on the wall from `(u0, v0)` to
/// `(u1, v1)`; wall above the last story becomes solid.
#[allow(clippy::too_many_arguments)]
pub fn grid(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    [u0, u1]: [f32; 2],
    [v0, v1]: [f32; 2],
    floors: u32,
    g: &Grid,
    detail: Detail,
) {
    let usable = u1 - u0 - 2.0 * g.corner;
    let bays = (usable / g.bay).round() as i32;
    if bays < 1 || usable < g.bay * 0.75 || floors == 0 {
        b.rect(g.wall, f, u0, u1, v0, v1, 0.0);
        return;
    }
    let bay = usable / bays as f32;
    let left = u0 + g.corner;
    let along = fit(g.wall.spacing().x, bay);
    let up = fit(g.wall.spacing().y, g.story);
    let mut g = *g;
    if along.is_none() {
        g.wall = g.wall.unjointed();
        g.pier_skin = g.pier_skin.unjointed();
    }
    let g = &g;
    let near = detail == Detail::Near;
    // Flat versions stack the layers in front of the wall plane instead.
    let (glass_d, pier_d, span_d) = if near {
        (-g.recess, 0.0, -g.spandrel_in)
    } else {
        (-0.05, 0.0, -0.02)
    };
    let top = (v0 + floors as f32 * g.story).min(v1);
    let area = [left, u1 - g.corner, v0, top];
    let cells = [Vec2::new(bay, g.story), Vec2::new(left, v0)];
    if near {
        p.panes(b, f, g.glass, area, glass_d, cells);
    } else {
        let head = 1.0 - (g.sill + g.window) / g.story;
        let margins = [g.pier / 2.0 / bay, g.sill / g.story, head];
        p.sunken_panes(b, f, g.glass, area, glass_d, cells, margins);
    }

    let first = b.mark();
    let solid = |b: &mut Builder, s: Skin, [a, z, low, high]: [f32; 4], d: f32, omit: u8| {
        b.rect(s, f, a, z, low, high, d);
        sheltered(b, |b| {
            b.bar(s, f, a, z, low, high, glass_d, d, omit | skip::FRONT);
        });
    };
    let half = g.pier / 2.0;
    let sides = if near {
        skip::BACK | skip::CAPS
    } else {
        !skip::FRONT
    };
    for i in 0..=bays {
        let c = left + i as f32 * bay;
        let a = if i == 0 { u0 } else { c - half };
        let z = if i == bays { u1 } else { c + half };
        let omit =
            sides | if i == 0 { skip::LEFT } else { 0 } | if i == bays { skip::RIGHT } else { 0 };
        solid(b, g.pier_skin, [a, z, v0, top], pier_d, omit);
    }
    // Spandrels run from each window's head to the next window's sill.
    let sides = if near {
        skip::BACK | skip::ENDS
    } else {
        !skip::FRONT
    };
    let mut from = v0;
    for k in 0..=floors {
        let floor = v0 + k as f32 * g.story;
        let to = if k == floors {
            top
        } else {
            (floor + g.sill).min(top)
        };
        if to > from {
            let omit = sides
                | if k == 0 { skip::BOTTOM } else { 0 }
                | if k == floors { skip::TOP } else { 0 };
            solid(b, g.wall, [u0 + 0.01, u1 - 0.01, from, to], span_d, omit);
        }
        from = floor + g.sill + g.window;
    }
    if let Some(k) = along {
        let k = Vec2::new(k, up.unwrap_or(1.0));
        let rows = g.wall.spacing().y;
        let foot = if rows > 0.0 {
            (v0 / rows).ceil() * rows
        } else {
            v0
        };
        b.map_uvs(first, |uv| {
            (uv - Vec2::new(left, v0)) * k + Vec2::new(0.0, foot)
        });
    }
    if detail == Detail::Middle {
        // One strip per story shows between the piers.
        for k in 0..floors {
            let s = v0 + k as f32 * g.story + g.sill;
            let h = (s + g.window).min(top);
            let sill = g.sills.unwrap_or(g.wall.shaded(1.15));
            b.rect(sill, f, left, u1 - g.corner, s - 0.12, s, -0.01);
            if let Some(stone) = g.lintels {
                b.rect(stone, f, left, u1 - g.corner, h, h + 0.24, -0.01);
            }
        }
    }
    if v1 > top + 0.01 {
        b.rect(g.wall, f, u0, u1, top, v1, 0.0);
    }
    if !near {
        return;
    }

    let frame = Skin::new(p.paint, g.frame);
    let t = 0.05;
    let (gd, fd) = (glass_d + 0.005, glass_d + 0.045);
    let omit = skip::BACK | skip::CAPS;
    let open = bay - g.pier;
    for i in 0..bays {
        let l = left + i as f32 * bay + half;
        let n = g.lights.max(1);
        for k in 0..=n {
            let c = l + open * k as f32 / n as f32;
            let c = c.within(l + t / 2.0, l + open - t / 2.0);
            b.bar(frame, f, c - t / 2.0, c + t / 2.0, v0, top, gd, fd, omit);
        }
    }
    let omit = skip::BACK | skip::ENDS;
    for k in 0..floors {
        let s = v0 + k as f32 * g.story + g.sill;
        let h = (s + g.window).min(top);
        let mut bars = vec![(s, s + t), (h - t, h)];
        if g.rail {
            let m = s + (h - s) * 0.52;
            bars.push((m - t / 2.0, m + t / 2.0));
        }
        for (a, z) in bars {
            b.bar(frame, f, left, u1 - g.corner, a, z, gd, fd - 0.004, omit);
        }
        for (stone, v, height, out) in [(g.sills, s, -0.12, 0.07), (g.lintels, h, 0.24, 0.025)] {
            let Some(stone) = stone else {
                continue;
            };
            let (a, z) = (v.min(v + height), v.max(v + height));
            // Only the fronts of high ones can be made out.
            let omit = if v < 30.0 { skip::BACK } else { !skip::FRONT };
            for i in 0..bays {
                let l = left + i as f32 * bay + half;
                b.bar(stone, f, l - 0.08, l + open + 0.08, a, z, -0.02, out, omit);
            }
        }
    }
}

/// Glass tower wall: one glass plane, spandrel panels, and a metal grid.
#[derive(Clone, Copy, Debug)]
pub struct Curtain {
    pub glass: Glass,
    /// Opaque band at each floor line; the metal's color when the band reads
    /// as metal or stone.
    pub spandrel: Skin,
    pub metal: Color,
    pub bay: f32,
    pub story: f32,
    /// Height of the spandrel band; 0 for all-glass walls.
    pub band: f32,
    /// Depth of the vertical fins.
    pub fin: f32,
    /// Width of the vertical fins.
    pub fin_width: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn curtain(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    [u0, u1]: [f32; 2],
    [v0, v1]: [f32; 2],
    c: &Curtain,
    detail: Detail,
) {
    let floors = ((v1 - v0) / c.story).round().max(1.0) as u32;
    let story = (v1 - v0) / floors as f32;
    let bays = ((u1 - u0) / c.bay).round().max(1.0) as u32;
    let bay = (u1 - u0) / bays as f32;
    // One room spans two panes.
    let room = Vec2::new(bay * (3.6 / bay).round().max(1.0), story);
    p.panes(
        b,
        f,
        c.glass,
        [u0, u1, v0, v1],
        0.0,
        [room, Vec2::new(u0, v0)],
    );
    let near = detail == Detail::Near;
    if c.band > 0.0 {
        for k in 0..=floors {
            let z = v0 + k as f32 * story;
            let (a, z) = ((z - c.band * 0.65).max(v0), (z + c.band * 0.35).min(v1));
            let (depth, omit) = if near {
                (0.04, skip::BACK | skip::ENDS)
            } else {
                (0.02, !skip::FRONT)
            };
            b.bar(c.spandrel, f, u0, u1, a, z, 0.0, depth, omit);
        }
    }
    let metal = Skin::new(p.paint, c.metal);
    if near {
        let omit = skip::BACK | skip::CAPS;
        let w = c.fin_width / 2.0;
        for i in 0..=bays {
            let u = (u0 + i as f32 * bay).within(u0 + w, u1 - w);
            b.bar(metal, f, u - w, u + w, v0, v1, 0.0, c.fin.max(0.05), omit);
        }
        if c.band <= 0.0 {
            for k in 0..=floors {
                let v = (v0 + k as f32 * story).within(v0 + 0.03, v1 - 0.03);
                b.rect(metal, f, u0, u1, v - 0.03, v + 0.03, 0.045);
            }
        }
    } else if c.fin > 0.12 && detail == Detail::Middle {
        for i in 0..=bays {
            let u = u0 + i as f32 * bay;
            b.rect(
                metal,
                f,
                u - c.fin_width / 2.0,
                u + c.fin_width / 2.0,
                v0,
                v1,
                0.04,
            );
        }
    }
}

/// Opening in a [`punched`] wall, in wall coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    pub u0: f32,
    pub u1: f32,
    pub v0: f32,
    pub v1: f32,
    pub fill: Fill,
}

impl Opening {
    pub fn new(center: f32, width: f32, v0: f32, height: f32, fill: Fill) -> Self {
        Self {
            u0: center - width / 2.0,
            u1: center + width / 2.0,
            v0,
            v1: v0 + height,
            fill,
        }
    }

    fn overlaps(&self, o: &Self) -> bool {
        self.u0 < o.u1 && o.u0 < self.u1 && self.v0 < o.v1 && o.v0 < self.v1
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    Window(Window),
    /// Panel door, with a small light when set.
    Door {
        color: Color,
        light: bool,
    },
    /// Glazed commercial door; pairs when wider than 1.4 m.
    GlassDoor(Color),
    /// Sectional door with raised panels.
    Garage(Color),
    /// Roll-up steel door.
    Dock(Color),
    /// Unlit depth, e.g., a breezeway or a parking deck.
    Void,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub glass: Glass,
    pub frame: Color,
    pub across: u8,
    pub down: u8,
    /// Casing around the opening, and the sill.
    pub trim: Option<Skin>,
    pub recess: f32,
    /// Room that several windows look into, as [`Palette::panes`] takes one.
    /// Otherwise, each window shows a separate room.
    pub room: Option<[Vec2; 2]>,
}

impl Window {
    pub fn new(glass: Glass, frame: Color, across: u8, down: u8) -> Self {
        Self {
            glass,
            frame,
            across,
            down,
            trim: None,
            recess: 0.1,
            room: None,
        }
    }

    pub fn trimmed(self, s: Skin) -> Self {
        Self {
            trim: Some(s),
            ..self
        }
    }
}

const RISER: f32 = 0.18;
const TREAD: f32 = 0.3;
/// Depth of the highest step.
const LANDING: f32 = 0.5;

/// Meters from the wall which [`steps`] take up for a floor `drop` above the
/// ground.
pub fn stoop(drop: f32) -> f32 {
    if (0.03..1.5).contains(&drop) {
        LANDING + TREAD * ((drop / RISER).ceil() - 1.0)
    } else {
        0.0
    }
}

/// Concrete steps before a door, from a floor at `v` down to the `ground`.
pub fn steps(b: &mut Builder, f: &Frame, [u0, u1]: [f32; 2], v: f32, ground: f32) {
    let drop = v - ground;
    if stoop(drop) == 0.0 {
        return;
    }
    // The ground may dip between the points where it was measured.
    let foot = ground.min(0.0) - 0.3;
    let n = (drop / RISER).ceil() as u32;
    let s = Skin::from(Surface::ConcretePanel);
    let mut inner = 0.0;
    for k in 0..n {
        let outer = LANDING + TREAD * k as f32;
        let top = v - drop * k as f32 / n as f32;
        let (a, z) = (u0 - 0.1, u1 + 0.1);
        let omit = skip::BACK | skip::BOTTOM;
        b.bar(s, f, a, z, foot, top, inner, outer, omit);
        inner = outer;
    }
}

/// Solid wall `[u0, u1] x [v0, v1]` with holes.  Openings that leave the wall
/// or overlap an earlier one are dropped.
pub fn punched(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    wall: Skin,
    r: [f32; 4],
    openings: &[Opening],
    detail: Detail,
) {
    let [u0, u1, v0, v1] = r;
    let mut kept: Vec<Opening> = Vec::with_capacity(openings.len());
    for o in openings {
        let fits = o.u0 >= u0 + 0.05 && o.u1 <= u1 - 0.05 && o.v0 >= v0 - 1e-3 && o.v1 <= v1 - 0.02;
        if fits && !kept.iter().any(|k| k.overlaps(o)) {
            kept.push(*o);
        }
    }
    if detail == Detail::Near {
        solid_around(b, f, wall, r, &kept);
    } else {
        b.rect(wall, f, u0, u1, v0, v1, 0.0);
    }
    for o in &kept {
        fill(b, p, f, wall, o, detail);
    }
}

fn solid_around(b: &mut Builder, f: &Frame, wall: Skin, r: [f32; 4], holes: &[Opening]) {
    let [u0, u1, v0, v1] = r;
    let mut cuts = vec![u0, u1];
    cuts.extend(holes.iter().flat_map(|o| [o.u0, o.u1]));
    cuts.sort_by(f32::total_cmp);
    cuts.dedup_by(|a, b| *a - *b < 1e-3);
    // Strips between cuts; neighbors with the same holes would only differ at
    // an opening's edge, so no merging is needed.
    for w in cuts.windows(2) {
        let mid = (w[0] + w[1]) / 2.0;
        let mut spans: Vec<(f32, f32)> = holes
            .iter()
            .filter(|o| o.u0 < mid && o.u1 > mid)
            .map(|o| (o.v0, o.v1))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = v0;
        for (a, z) in spans.into_iter().chain([(v1, v1)]) {
            // Gables and upper floors start higher.
            if from == v0 && v0 < 3.1 {
                b.soiled(wall, f, [w[0], w[1], from, a], 0.0);
            } else {
                b.rect(wall, f, w[0], w[1], from, a, 0.0);
            }
            from = z;
        }
    }
}

/// Runs `f` for the sides of openings, which see less of the sky than the
/// wall does.
fn sheltered(b: &mut Builder, f: impl FnOnce(&mut Builder)) {
    b.shaded((b.sky as u32 * 3 / 4) as u8, f);
}

/// Four faces that lead from the wall surface back to `-depth`.
pub fn reveal(b: &mut Builder, f: &Frame, s: Skin, [u0, u1, v0, v1]: [f32; 4], depth: f32) {
    let s = s.bare();
    let quad = |b: &mut Builder, a: (f32, f32), z: (f32, f32)| {
        b.quad(
            s,
            [
                f.at(a.0, a.1, 0.0),
                f.at(z.0, z.1, 0.0),
                f.at(z.0, z.1, -depth),
                f.at(a.0, a.1, -depth),
            ],
        );
    };
    sheltered(b, |b| {
        quad(b, (u0, v0), (u1, v0));
        quad(b, (u1, v0), (u1, v1));
        quad(b, (u1, v1), (u0, v1));
        quad(b, (u0, v1), (u0, v0));
    });
}

pub(crate) fn fill(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    wall: Skin,
    o: &Opening,
    detail: Detail,
) {
    let r = [o.u0, o.u1, o.v0, o.v1];
    let near = detail == Detail::Near;
    let depth = match o.fill {
        Fill::Window(w) => w.recess,
        Fill::Door { .. } | Fill::GlassDoor(_) => 0.14,
        Fill::Garage(_) | Fill::Dock(_) => 0.2,
        Fill::Void => 1.6,
    };
    if near {
        reveal(b, f, wall, r, depth);
    }
    let d = if near { -depth } else { 0.03 };
    let (w, h) = (o.u1 - o.u0, o.v1 - o.v0);
    match o.fill {
        Fill::Window(win) => window(b, p, f, r, d, &win, detail),
        Fill::Door { color, light } => {
            let s = Skin::new(p.paint, color);
            b.rect(s, f, o.u0, o.u1, o.v0, o.v1, d);
            if !near {
                return;
            }
            // Jambs and a head of folded steel or wood.
            let jamb = s.shaded(0.7);
            let (t, proud) = (0.05, d + 0.06);
            let sides = skip::BACK | skip::CAPS;
            for (a, z, outer) in [(o.u0, o.u0 + t, skip::LEFT), (o.u1 - t, o.u1, skip::RIGHT)] {
                b.bar(jamb, f, a, z, o.v0, o.v1, d, proud, sides | outer);
            }
            let sides = skip::BACK | skip::ENDS | skip::TOP;
            b.bar(jamb, f, o.u0, o.u1, o.v1 - t, o.v1, d, proud, sides);
            let dark = s.shaded(0.8);
            let omit = skip::BACK;
            let trim = s.shaded(1.35);
            let (l, r) = (o.u0 + 0.05, o.u1 - 0.05);
            for [a, z, v0, v1] in [
                [o.u0, l, o.v0, o.v1],
                [r, o.u1, o.v0, o.v1],
                [l, r, o.v1 - 0.05, o.v1],
            ] {
                b.bar(trim, f, a, z, v0, v1, d, d + 0.05, omit);
            }
            // Most steel doors are flat, and many have a kick plate or a small
            // window.
            let at = f.at(o.u0, o.v0, 0.0);
            let mut rng = Rng::at(at.x * 3.0, at.y * 3.0);
            let flat = !light && rng.chance(0.7);
            if flat && rng.chance(0.6) {
                b.rect(
                    p.steel,
                    f,
                    l + 0.03,
                    r - 0.03,
                    o.v0 + 0.03,
                    o.v0 + 0.3,
                    d + 0.004,
                );
            }
            if flat && rng.chance(0.5) {
                let win = Window::new(Glass::Shop, color, 1, 1);
                let u = o.u1 - w * 0.3;
                let r = [u - 0.1, u + 0.1, o.v0 + h * 0.6, o.v0 + h * 0.86];
                window(b, p, f, r, d + 0.01, &win, detail);
            }
            let panels = [(0.08, 0.4), if light { (0.45, 0.6) } else { (0.45, 0.92) }];
            for (a, z) in panels.into_iter().filter(|_| !flat) {
                for (l, r) in [(0.12, 0.46), (0.54, 0.88)] {
                    b.bar(
                        dark,
                        f,
                        o.u0 + w * l,
                        o.u0 + w * r,
                        o.v0 + h * a,
                        o.v0 + h * z,
                        d,
                        d + 0.012,
                        omit,
                    );
                }
            }
            if light {
                let r = [
                    o.u0 + w * 0.14,
                    o.u1 - w * 0.14,
                    o.v0 + h * 0.68,
                    o.v0 + h * 0.93,
                ];
                window(
                    b,
                    p,
                    f,
                    r,
                    d + 0.01,
                    &Window::new(Glass::Home, color, 3, 1),
                    detail,
                );
            }
            let knob = f.at(o.u1 - w * 0.09, o.v0 + h * 0.46, d + 0.05);
            b.sphere(p.steel, knob, 0.032, 6);
        }
        Fill::GlassDoor(color) => {
            let n = if w > 1.4 { 2 } else { 1 };
            let win = Window {
                recess: 0.0,
                ..Window::new(Glass::Shop, color, n, 1)
            };
            window(b, p, f, r, d, &win, detail);
            if near {
                for k in 0..n {
                    let leaf = w / n as f32;
                    let l = o.u0 + leaf * k as f32;
                    let s = Skin::new(p.paint, color);
                    b.bar(s, f, l, l + leaf, o.v0, o.v0 + 0.2, d, d + 0.05, skip::BACK);
                    let side = if k == 0 && n == 2 {
                        l + leaf - 0.12
                    } else {
                        l + 0.12
                    };
                    b.pipe(
                        p.steel,
                        &[
                            f.at(side, o.v0 + 0.85, d + 0.1),
                            f.at(side, o.v0 + 1.25, d + 0.1),
                        ],
                        0.014,
                        6,
                    );
                }
            }
        }
        Fill::Garage(color) => {
            let s = Skin::new(p.paint, color);
            b.rect(s, f, o.u0, o.u1, o.v0, o.v1, d);
            if !near {
                return;
            }
            let rows = 4;
            let cols = (w / 0.62).round().max(2.0) as u32;
            let (pw, ph) = (w / cols as f32, h / rows as f32);
            let dark = s.shaded(0.86);
            for i in 0..rows {
                let v = o.v0 + ph * i as f32;
                b.rect(s.shaded(0.55), f, o.u0, o.u1, v, v + 0.012, d + 0.004);
                for k in 0..cols {
                    let u = o.u0 + pw * k as f32;
                    b.rect(
                        dark,
                        f,
                        u + 0.07,
                        u + pw - 0.07,
                        v + 0.1,
                        v + ph - 0.1,
                        d + 0.004,
                    );
                }
            }
        }
        Fill::Dock(color) => {
            let s = Skin::new(Surface::MetalCorrugated.into(), color);
            // Slats run across.
            let (a, z) = (Vec2::new(o.v0, o.u0), Vec2::new(o.v1, o.u1));
            let c = [
                f.at(o.u0, o.v0, d),
                f.at(o.u1, o.v0, d),
                f.at(o.u1, o.v1, d),
                f.at(o.u0, o.v1, d),
            ];
            b.quad_uv(s, c, [a, Vec2::new(a.x, z.y), z, Vec2::new(z.x, a.y)]);
        }
        Fill::Void => b.shaded(20, |b| {
            b.rect(p.void, f, o.u0, o.u1, o.v0, o.v1, d);
        }),
    }
}

/// Glass with a frame, muntins, and optional casing, `d` from the frame's
/// plane.
pub fn window(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    [u0, u1, v0, v1]: [f32; 4],
    d: f32,
    w: &Window,
    detail: Detail,
) {
    let size = Vec2::new(u1 - u0, v1 - v0);
    // The room is a little larger than the window, with the floor below.
    let (cell, below): (Vec2, f32) = if w.glass == Glass::Shop {
        (
            Vec2::new(size.x.max(3.0) * 1.05, SHOP_ROOM.y.max(size.y + 0.4)),
            0.1,
        )
    } else {
        (
            Vec2::new(size.x.max(1.8) * 1.4, 3.0f32.max(size.y + 0.6)),
            0.8,
        )
    };
    let c = f.at(u0, v0, 0.0);
    let salt = ((c.x * 3.1 + c.y * 7.7 + c.z * 1.3).abs() % 61.0).floor();
    let origin = Vec2::new(
        u0 - (cell.x - size.x) / 2.0 - salt * cell.x,
        v0 - below.min(cell.y - size.y),
    );
    let r = [u0, u1, v0, v1];
    if detail == Detail::Near || w.glass == Glass::Shop || w.recess < 0.05 {
        let room = w.room.unwrap_or([cell, origin]);
        p.panes(b, f, w.glass, r, d, room);
    } else {
        let low = below.min(cell.y - size.y) / cell.y;
        let side = (1.0 - size.x / cell.x) / 2.0;
        let margins = [side, low, 1.0 - low - size.y / cell.y];
        p.sunken_panes(b, f, w.glass, r, d, [cell, origin], margins);
    }
    if detail == Detail::Far {
        return;
    }
    if let (Some(t), Detail::Middle) = (w.trim, detail) {
        // From far away, a panel behind the glass passes for the casing.
        let [a, z, low, top] = [u0 - 0.1, u1 + 0.1, v0 - 0.07, v1 + 0.13];
        b.rect(t, f, a, z, low, top, d - 0.014);
        return;
    }
    if let Some(t) = w.trim {
        let k = 0.1;
        let omit = skip::BACK;
        let (d0, d1) = (0.0, 0.03);
        b.bar(
            t,
            f,
            u0 - k,
            u0,
            v0,
            v1,
            d0,
            d1,
            omit | skip::CAPS | skip::RIGHT,
        );
        b.bar(
            t,
            f,
            u1,
            u1 + k,
            v0,
            v1,
            d0,
            d1,
            omit | skip::CAPS | skip::LEFT,
        );
        b.bar(t, f, u0 - k, u1 + k, v1, v1 + k * 1.3, d0, d1 + 0.01, omit);
        b.bar(
            t,
            f,
            u0 - k - 0.03,
            u1 + k + 0.03,
            v0 - 0.07,
            v0,
            d0,
            0.07,
            omit,
        );
    }
    if detail == Detail::Middle {
        return;
    }
    let s = Skin::new(p.paint, w.frame);
    let (e, m) = (0.055, 0.028);
    let (d0, d1) = (d + 0.004, d + 0.04);
    let omit = skip::BACK;
    b.bar(
        s,
        f,
        u0,
        u0 + e,
        v0,
        v1,
        d0,
        d1,
        omit | skip::CAPS | skip::LEFT,
    );
    b.bar(
        s,
        f,
        u1 - e,
        u1,
        v0,
        v1,
        d0,
        d1,
        omit | skip::CAPS | skip::RIGHT,
    );
    b.bar(
        s,
        f,
        u0 + e,
        u1 - e,
        v0,
        v0 + e,
        d0,
        d1,
        omit | skip::ENDS | skip::BOTTOM,
    );
    b.bar(
        s,
        f,
        u0 + e,
        u1 - e,
        v1 - e,
        v1,
        d0,
        d1,
        omit | skip::ENDS | skip::TOP,
    );
    // Muntins are too thin to need sides.
    for k in 1..w.across {
        let u = u0 + size.x * k as f32 / w.across as f32;
        b.rect(s, f, u - m, u + m, v0 + e, v1 - e, d1 - 0.006);
    }
    for k in 1..w.down {
        let v = v0 + size.y * k as f32 / w.down as f32;
        b.rect(s, f, u0 + e, u1 - e, v - m, v + m, d1 - 0.004);
    }
}

/// Projecting molding along a wall: steps of `(height, depth)` from the
/// bottom up.
pub fn cornice(
    b: &mut Builder,
    f: &Frame,
    s: Skin,
    [u0, u1]: [f32; 2],
    v: f32,
    steps: &[(f32, f32)],
) {
    let mut at = v;
    for &(h, d) in steps {
        b.bar(s, f, u0 - d, u1 + d, at, at + h, 0.0, d, skip::BACK);
        at += h;
    }
}

/// Row of small blocks under a cornice.
pub fn dentils(
    b: &mut Builder,
    f: &Frame,
    s: Skin,
    [u0, u1]: [f32; 2],
    v: f32,
    [w, h, d]: [f32; 3],
) {
    let n = ((u1 - u0) / (w * 2.0)).round().max(1.0) as u32;
    let step = (u1 - u0) / n as f32;
    for i in 0..n {
        let u = u0 + (i as f32 + 0.5) * step;
        b.bar(
            s,
            f,
            u - w / 2.0,
            u + w / 2.0,
            v,
            v + h,
            0.0,
            d,
            skip::BACK | skip::TOP,
        );
    }
}

/// Sloped fabric awning over `[u0, u1]`, with a valance and closed ends.
pub fn awning(
    b: &mut Builder,
    f: &Frame,
    [u0, u1]: [f32; 2],
    [v0, v1]: [f32; 2],
    out: f32,
    colors: [Color; 2],
) {
    let cloth = |c| Skin::new(Surface::Plaster.into(), c);
    let valance = 0.25;
    let stripes = if colors[0] == colors[1] {
        1
    } else {
        ((u1 - u0) / 0.3).round().max(1.0) as u32
    };
    for i in 0..stripes {
        let at = |k: u32| u0 + (u1 - u0) * k as f32 / stripes as f32;
        let (a, z) = (at(i), at(i + 1));
        let s = cloth(colors[i as usize % 2]);
        let (top, low) = (v1, v0 + valance);
        let c = [
            f.at(a, low, out),
            f.at(z, low, out),
            f.at(z, top, 0.02),
            f.at(a, top, 0.02),
        ];
        b.quad(s, c);
        b.shaded(120, |b| {
            b.quad(
                s.shaded(0.6),
                [c[1], c[0], c[3], c[2]].map(|p| p - Vec3::Z * 0.02),
            );
        });
        b.rect(s, f, a, z, v0, low, out);
    }
    let end = cloth(shade(colors[0], 0.85));
    for (u, flip) in [(u0, false), (u1, true)] {
        let t = [
            f.at(u, v0 + valance, 0.02),
            f.at(u, v0 + valance, out),
            f.at(u, v1, 0.02),
        ];
        b.tri(end, if flip { [t[1], t[0], t[2]] } else { t });
    }
}

/// Like [`awning`], in the shape of a quarter of a barrel.
pub fn round_awning(
    b: &mut Builder,
    f: &Frame,
    ends: [f32; 2],
    [v0, v1]: [f32; 2],
    out: f32,
    color: Color,
) {
    const SIDES: u32 = 6;
    let cloth = Skin::new(Surface::Plaster.into(), color);
    let low = v0 + 0.22;
    let arc = (0..=SIDES).map(|k| {
        let (sin, cos) = (FRAC_PI_2 * k as f32 / SIDES as f32).sin_cos();
        Vec2::new((out * cos).max(0.02), low + (v1 - low) * sin)
    });
    let profile: Vec<Vec2> = [Vec2::new(0.02, low)].into_iter().chain(arc).collect();
    b.sweep(cloth, f, ends, &profile, true);
    b.rect(cloth, f, ends[0], ends[1], v0, low, out);
    for (u, turn) in [(ends[0], -1.0), (ends[1], 1.0)] {
        let side = Frame {
            o: f.at(u, 0.0, 0.0),
            r: f.n * -turn,
            up: f.up,
            n: f.r * turn,
        };
        let (a, z) = if turn > 0.0 { (-out, 0.0) } else { (0.0, out) };
        b.rect(cloth.shaded(0.85), &side, a, z, v0, low, 0.0);
    }
}

/// Wall lamp with a lit lens facing down and out; returns the lens position.
pub fn wall_lamp(b: &mut Builder, p: &Palette, f: &Frame, u: f32, v: f32, color: Color) -> Vec3 {
    let s = Skin::new(p.paint, color);
    b.bar(
        s,
        f,
        u - 0.09,
        u + 0.09,
        v,
        v + 0.28,
        0.0,
        0.14,
        skip::BACK | skip::BOTTOM,
    );
    let lens = f.at(u, v, 0.07);
    b.rect(
        p.lamp(Lamp::Warm),
        &shelf_down(f, u, v),
        -0.08,
        0.08,
        0.01,
        0.13,
        0.0,
    );
    lens
}

/// Horizontal frame at `(u, v)` that faces down, with `up` out of the wall.
pub fn shelf_down(f: &Frame, u: f32, v: f32) -> Frame {
    Frame {
        o: f.at(u, v, 0.0),
        r: f.r,
        up: f.n,
        n: -f.up,
    }
}

/// Offset for quads that would share a plane with a wall drawn elsewhere.
pub fn skip_flat(d: Detail) -> f32 {
    if d == Detail::Near { 0.002 } else { 0.0 }
}
