//! Roofs over the landings of high blocks, and large canopies of the same kinds,
//! in the shapes that aerial and street photos show.

use glam::Vec3;
use rtd_render::Surface;

use super::canopies;
use super::high_block::{HighBlock, LANE, Standing};
use crate::kit::{Builder, Color, Frame, Skin, WHITE, rgb, skip};
use crate::palette::{Lamp, Palette};
use crate::props::Site;

/// Height of the eaves above the platform.
const EAVE: f32 = 3.5;

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// Ridge along the track, and meters from the eaves to the ridge.
    Gable(f32),
    Hip,
    Vault,
    /// An arch along the track, not across.
    Arch,
    /// One slope, low beside the track.
    Shed,
    /// Flat panes.
    Glass,
    /// Bent panes which reach over from posts at the rear.
    Wing,
    /// Pitched panes under masts.
    Masts,
    /// The arches of Colfax, and the folded glass of Wadsworth.
    Truss,
    Folded,
}

#[derive(Clone, Copy)]
pub(super) struct Cover {
    shape: Shape,
    frame: Color,
    metal: Color,
    /// Height of the eaves above the platform.
    pub eave: f32,
    base: Base,
    pub crest: Crest,
    /// The posts stand behind the landing of a high block.
    pub rear: bool,
    /// Along the track.  Over a landing, from the end which lies away from the
    /// ramp, toward the ramp.
    along: [f32; 2],
    /// Away from the track.  Over a landing, from the edge beside the track.
    out: [f32; 2],
}

/// Foot of each post.
#[derive(Clone, Copy, PartialEq)]
enum Base {
    Concrete,
    /// A brick pier, meters high.
    Brick(f32),
    /// Brick from the platform to the roof.
    Pier,
}

/// Name signs of a large canopy, one at each end.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Crest {
    None,
    /// On the curve of the roof, above a band which tells the direction.
    Vault,
    /// An arch which stands above the ridge.
    Ridge,
    /// Englewood's board along the ridge.
    Board,
}

/// Where a roof stands on its posts, and what hangs below.
struct Stand {
    posts: Vec<f32>,
    masts: Vec<f32>,
    lamps: Vec<f32>,
    /// Distance of both from the frame's origin, away from the track.
    line: f32,
}

fn cover(name: &str) -> Cover {
    let on = |list: &[&str]| list.iter().any(|n| name.contains(n));
    let c = |shape, frame, metal, along, out| Cover {
        shape,
        frame: rgb(frame),
        metal: rgb(metal),
        eave: EAVE,
        base: Base::Concrete,
        crest: Crest::None,
        rear: false,
        along,
        out,
    };
    let (white, green) = (0xe4e6e4, 0x1e3a34);
    if on(&["Peoria"]) {
        return c(Shape::Wing, 0x20332b, 0xffffff, [-1.5, 10.8], [1.0, 4.7]);
    }
    if on(&["Colfax"]) {
        return c(Shape::Arch, white, 0xdfe2e1, [-0.9, 12.2], [0.7, 4.4]);
    }
    if on(&[
        "Florida",
        "Iliff",
        "Abilene",
        "13th",
        "Fitzsimons",
        "Aurora",
    ]) {
        return c(Shape::Arch, 0x2b2422, 0x9c4a3c, [-0.9, 12.2], [0.7, 4.4]);
    }
    if on(&["Lincoln", "Orchard", "Dry Creek", "Arapahoe", "County Line"]) {
        let shape = Shape::Gable(1.1);
        return c(shape, 0x1f2a26, 0x3f7a66, [-0.4, 8.3], [0.3, 5.4]);
    }
    if on(&[
        "Yale",
        "Southmoor",
        "University of Denver",
        "Nine Mile",
        "Belleview",
        "Colorado",
        "Louisiana",
        "Dayton",
    ]) {
        let frame = if on(&["University"]) { 0x5a1f24 } else { white };
        return c(Shape::Masts, frame, 0xffffff, [-0.2, 9.1], [0.6, 5.4]);
    }
    if on(&["Sky Ridge", "Ridgegate", "Lone Tree"]) {
        return c(Shape::Vault, white, 0xdfe2e1, [-1.5, 3.2], [0.4, 3.5]);
    }
    if on(&["Wadsworth"]) {
        return c(Shape::Glass, white, 0xffffff, [-1.5, 3.2], [0.3, 2.8]);
    }
    if on(&["Ball Arena", "Empower"]) {
        return c(Shape::Gable(0.6), green, 0x3f7a66, [-1.7, 3.1], [0.4, 3.9]);
    }
    if on(&["Englewood"]) {
        return c(Shape::Hip, green, 0x2f7a5c, [-1.3, 3.2], [0.1, 3.1]);
    }
    if on(&[
        "Auraria West",
        "Decatur",
        "Federal",
        "Knox",
        "Perry",
        "Sheridan",
        "Lamar",
        "Garrison",
        "Oak",
        "Red Rocks",
        "Jeffco",
    ]) {
        let shape = Shape::Gable(0.5);
        return c(shape, 0x23272a, 0xc98a5a, [-2.0, 3.1], [0.6, 2.9]);
    }
    c(Shape::Vault, green, 0xd9ddda, [-1.5, 3.2], [0.1, 3.2])
}

/// A large canopy of a station, `long` meters along the track, with the middle
/// at the origin.
pub(super) fn large(name: &str, long: f32) -> Cover {
    let mut c = cover(name);
    let on = |list: &[&str]| list.iter().any(|n| name.contains(n));
    let wide = match c.shape {
        Shape::Arch if on(&["Colfax"]) => {
            c.shape = Shape::Truss;
            2.6
        }
        Shape::Glass => {
            c.shape = Shape::Folded;
            5.8
        }
        Shape::Hip => {
            c.crest = Crest::Board;
            3.1
        }
        Shape::Arch => 3.8,
        Shape::Masts => 5.0,
        Shape::Wing => 3.7,
        _ if on(&["Lincoln", "Orchard", "Dry Creek", "Arapahoe", "County Line"]) => 5.4,
        _ if on(&["Ball Arena", "Empower"]) => {
            c.crest = Crest::Ridge;
            3.7
        }
        _ if on(&["Sky Ridge", "Ridgegate", "Lone Tree"]) => {
            c.eave = 3.7;
            c.base = Base::Brick(1.05);
            4.7
        }
        _ if on(&["Perry", "Garrison", "Decatur", "Oak"]) => {
            c.shape = Shape::Shed;
            c.eave = 3.1;
            c.base = Base::Pier;
            2.8
        }
        Shape::Gable(_) if on(&["Auraria West"]) => 3.75,
        Shape::Gable(_) => {
            c.shape = Shape::Gable(0.8);
            3.9
        }
        _ => {
            c.crest = Crest::Vault;
            c.base = Base::Brick(0.55);
            3.3
        }
    };
    c.along = [-long / 2.0, long / 2.0];
    c.out = [-wide / 2.0, wide / 2.0];
    c
}

/// Draws a large canopy on a frame at the middle, which faces the track.
pub(super) fn canopy(b: &mut Builder, pal: &Palette, f: &Frame, c: &Cover, fine: bool) {
    let half = c.along[1];
    match c.shape {
        Shape::Truss => return canopies::truss(b, pal, f, half, fine),
        Shape::Folded => return canopies::folded(b, pal, f, [half, c.out[1]], fine),
        _ => {}
    }
    let even = |inset: f32, step: f32| -> Vec<f32> {
        let long = 2.0 * (half - inset);
        if long < 1.0 {
            return vec![0.0];
        }
        let n = (long / step).round().max(1.0);
        (0..=n as i32)
            .map(|i| long * (i as f32 / n - 0.5))
            .collect()
    };
    let posts = if c.shape == Shape::Arch {
        [-0.81, -0.37, 0.37, 0.81].map(|t| t * half).to_vec()
    } else {
        even(2.35, 4.7)
    };
    let stand = Stand {
        masts: posts.clone(),
        posts,
        lamps: even(3.7, 5.4),
        line: -c.posts(),
    };
    roof(b, pal, f, 1.0, c, &stand, fine);
}

impl Cover {
    /// Distance of the posts of a large canopy from the middle, toward the track.
    pub fn posts(&self) -> f32 {
        if self.shape == Shape::Wing || self.rear {
            0.45 - self.out[1]
        } else {
            0.0
        }
    }

    pub fn widened(self, wide: f32) -> Self {
        Self {
            out: [-wide / 2.0, wide / 2.0],
            ..self
        }
    }

    pub fn width(&self) -> f32 {
        self.out[1] - self.out[0]
    }

    /// The same roof, higher, with posts of steel on concrete.
    pub fn raised(self, by: f32) -> Self {
        Self {
            eave: self.eave + by,
            base: Base::Concrete,
            crest: Crest::None,
            ..self
        }
    }
}

impl Shape {
    /// Meters above the eaves, `x` of the way from the middle to an edge.
    fn rise(self, x: f32) -> f32 {
        match self {
            Shape::Gable(h) => h * (1.0 - x.abs()),
            Shape::Hip => 0.9 * (1.0 - x.abs()),
            Shape::Masts => 1.0 - x.abs(),
            Shape::Vault | Shape::Wing => 0.6 * (1.0 - x * x),
            Shape::Arch => 1.5 * (1.0 - x * x),
            Shape::Shed => 0.45 * x,
            Shape::Glass | Shape::Truss | Shape::Folded => 0.0,
        }
    }

    fn panes(self) -> bool {
        matches!(self, Shape::Glass | Shape::Wing | Shape::Masts)
    }
}

/// Draws `q` with the side that faces up in `top`, and the other in `under`.
pub(super) fn sheet(b: &mut Builder, top: Skin, under: Skin, q: [Vec3; 4]) {
    let up = (q[1] - q[0]).cross(q[3] - q[0]).z > 0.0;
    let back = [q[1], q[0], q[3], q[2]];
    let (over, below) = if up { (q, back) } else { (back, q) };
    b.quad(top, over);
    b.quad(under, below.map(|p| p - Vec3::Z * 0.05));
}

pub(super) fn draw(s: &mut Site, block: &Standing, name: &str) {
    let n = block.to_track;
    let f = Frame::facing(s.local(block.corner), n.y.atan2(n.x));
    let c = cover(name);
    let ahead = -block.lead.dot(f.r.truncate()).signum();
    let [t0, t1] = c.along;
    // Posts stand clear of the ramp, and of the way to the ramp's foot.
    let (posts, line) = if c.shape == Shape::Wing {
        let step = (t1 - t0) / 4.0;
        let posts = (0..4).map(|k| t0 + step * (k as f32 + 0.5)).collect();
        (posts, c.out[1] - 0.4)
    } else if t1 - t0 > 6.0 {
        let posts = vec![t0 + 1.3, (t0 + t1) / 2.0, t1 - 1.3];
        (posts, (c.out[0] + c.out[1]) / 2.0)
    } else if block.block.fold {
        (vec![t0 + 0.4, t0 + 1.3], LANE)
    } else {
        (vec![0.4, 1.8], HighBlock::WIDTH + 0.25)
    };
    let stand = Stand {
        posts,
        masts: vec![t0 + 2.4, t1 - 2.4],
        lamps: vec![(t0.max(0.0) + t1.min(3.2)) / 2.0],
        line,
    };
    let pal = &s.lib.palette;
    roof(&mut s.near, pal, &f, ahead, &c, &stand, true);
    roof(&mut s.far, pal, &f, ahead, &c, &stand, false);
}

/// `ahead` is 1 or -1, for a cover that runs to the right or to the left.
fn roof(
    b: &mut Builder,
    pal: &Palette,
    f: &Frame,
    ahead: f32,
    c: &Cover,
    stand: &Stand,
    fine: bool,
) {
    let frame = pal.painted(c.frame);
    let at = |t: f32, v: f32, d: f32| f.at(ahead * t, v, -d);
    let middle = |[lo, hi]: [f32; 2]| ((lo + hi) / 2.0, (hi - lo) / 2.0);
    let ((t_mid, t_half), (d_mid, d_half)) = (middle(c.along), middle(c.out));
    // `x` runs across the bend or the ridge, and `y` along, both from -1 to 1.
    let spot = |x: f32, y: f32, lift: f32| {
        let v = c.eave + c.shape.rise(x) + lift;
        if c.shape == Shape::Arch {
            at(t_mid + x * t_half, v, d_mid + y * d_half)
        } else {
            at(t_mid + y * t_half, v, d_mid + x * d_half)
        }
    };
    let long = if c.shape == Shape::Arch {
        d_half
    } else {
        t_half
    };
    // Half of the length at the ridge, where a hip roof is shorter.
    let ridge = if c.shape == Shape::Hip {
        (1.0 - d_half / t_half).max(0.1)
    } else {
        1.0
    };
    let reach = |x: f32| ridge + (1.0 - ridge) * x.abs();
    let count = match c.shape {
        Shape::Glass | Shape::Shed => 1,
        Shape::Gable(_) | Shape::Hip | Shape::Masts => 2,
        _ if fine => 8,
        _ => 4,
    };
    let section: Vec<f32> = (0..=count)
        .map(|i| i as f32 / count as f32 * 2.0 - 1.0)
        .collect();
    let surface = if c.shape == Shape::Vault {
        Surface::MetalCorrugated
    } else {
        Surface::MetalPanel
    };
    let metal = Skin::new(surface.into(), c.metal);
    let ribs = (long * 2.0 / if c.shape.panes() { 1.55 } else { 0.42 }).round();
    let ribs = (0..=ribs as i32).map(|k| k as f32 / ribs * 2.0 - 1.0);
    for w in section.windows(2) {
        let [x, z] = [w[0], w[1]];
        let q = [
            spot(x, -reach(x), 0.0),
            spot(x, reach(x), 0.0),
            spot(z, reach(z), 0.0),
            spot(z, -reach(z), 0.0),
        ];
        if c.shape.panes() {
            b.quad(pal.frosted, q);
        } else {
            sheet(b, metal, frame, q);
        }
        // Standing seams.
        if fine && matches!(c.shape, Shape::Gable(_) | Shape::Arch | Shape::Shed) {
            for y in ribs.clone() {
                let [p, r] = [spot(x, y, 0.0), spot(z, y, 0.0)];
                let lip = f.up * 0.04;
                b.quad(metal, [p, r, r + lip, p + lip]);
                b.quad(metal, [r, p, p + lip, r + lip]);
            }
        }
        // Fascia at the ends, along the bend.
        if c.shape != Shape::Hip {
            for y in [-1.0, 1.0] {
                fascia(b, frame, spot(x, y, 0.02), spot(z, y, 0.02));
            }
        }
    }
    if c.shape == Shape::Hip {
        for y in [-1.0f32, 1.0] {
            let q = [
                spot(-1.0, y, 0.0),
                spot(1.0, y, 0.0),
                spot(0.0, y * ridge, 0.0),
            ];
            let up = (q[1] - q[0]).cross(q[2] - q[0]).z > 0.0;
            let back = [q[1], q[0], q[2]];
            b.tri(metal, if up { q } else { back });
            b.tri(frame, if up { back } else { q });
            fascia(b, frame, q[0], q[1]);
        }
    }
    for x in [-1.0, 1.0] {
        fascia(b, frame, spot(x, -1.0, 0.02), spot(x, 1.0, 0.02));
    }
    if c.shape.panes() && fine {
        for y in ribs {
            let path: Vec<Vec3> = section.iter().map(|&x| spot(x, y, -0.05)).collect();
            b.pipe(frame, &path, 0.04, 4);
        }
    }
    if fine && matches!(c.shape, Shape::Gable(_) | Shape::Masts) {
        // Trusses close the ends.
        for y in [-1.0, 1.0] {
            let tie = [-1.0, 1.0].map(|x| spot(x, y, -0.14));
            b.pipe(frame, &tie, 0.05, 4);
            b.pipe(
                frame,
                &[tie[0].midpoint(tie[1]), spot(0.0, y, -0.1)],
                0.05,
                4,
            );
        }
    }

    let [t0, t1] = c.along;
    let line = stand.line;
    let sides = if fine { 10 } else { 4 };
    let under = |t: f32, d: f32| {
        let x = if c.shape == Shape::Arch {
            (t - t_mid) / t_half
        } else {
            (d - d_mid) / d_half
        };
        c.eave + c.shape.rise(x)
    };
    for &t in &stand.posts {
        let top = under(t, line) - 0.05;
        let low = match c.base {
            Base::Concrete => {
                let (foot, head) = (at(t, 0.0, line), at(t, 0.25, line));
                b.tube(Surface::ConcreteWall, foot, head, 0.24, 0.24, sides, true);
                0.25
            }
            Base::Brick(h) => {
                pier(b, f, [ahead * t, -line], h, 0.36);
                h
            }
            Base::Pier => {
                pier(b, f, [ahead * t, -line], c.eave - 0.35, 0.26);
                c.eave - 0.35
            }
        };
        let (foot, head) = (at(t, low, line), at(t, top, line));
        b.tube(frame, foot, head, 0.12, 0.12, sides, false);
        for d in [c.out[0] + 0.15, c.out[1] - 0.15] {
            if (d - line).abs() < 0.5 {
                continue;
            }
            let end = at(t, under(t, d) - 0.12, d);
            b.pipe(frame, &[at(t, top - 0.12, line), end], 0.06, 4);
            let brace = [
                at(t, c.eave - 0.9, line),
                end.lerp(at(t, top - 0.12, line), 0.4),
            ];
            b.pipe(frame, &brace, 0.045, 4);
        }
    }
    if c.shape != Shape::Arch {
        let (u0, u1) = (ahead * (t0 + 0.1), ahead * (t1 - 0.1));
        let v = under(t_mid, line);
        b.bar(
            frame,
            f,
            u0.min(u1),
            u0.max(u1),
            v - 0.22,
            v - 0.06,
            -line - 0.07,
            -line + 0.07,
            skip::TOP,
        );
    }
    if c.shape == Shape::Masts {
        for t in &stand.masts {
            mast(b, pal, f, c, ahead * t, fine);
        }
    }
    for &t in &stand.lamps {
        let place = at(t, c.eave - 0.1, line + (d_mid - line) * 0.8);
        b.disc(pal.lamp(Lamp::Ceiling), place, -f.up, 0.12, sides);
    }
}

/// Brick around a post, under a cap of concrete.
pub(super) fn pier(b: &mut Builder, f: &Frame, [u, d]: [f32; 2], h: f32, half: f32) {
    let brick = Surface::BrickRed;
    let (r, cap) = (half, half + 0.05);
    b.bar(
        brick,
        f,
        u - r,
        u + r,
        0.0,
        h - 0.1,
        d - r,
        d + r,
        skip::CAPS,
    );
    let stone = Surface::ConcreteWall;
    b.bar(stone, f, u - cap, u + cap, h - 0.1, h, d - cap, d + cap, 0);
}

/// A board which hangs from `p` to `q`, seen from both sides.
pub(super) fn fascia(b: &mut Builder, frame: Skin, p: Vec3, q: Vec3) {
    let drop = Vec3::Z * 0.2;
    b.quad(frame, [p - drop, q - drop, q, p]);
    b.quad(frame, [q - drop, p - drop, p, q]);
}

/// A ladder of steel above the ridge, which holds the eaves by cables.
fn mast(b: &mut Builder, pal: &Palette, f: &Frame, c: &Cover, u: f32, fine: bool) {
    const TOP: f32 = 7.4;
    let frame = pal.painted(c.frame);
    let line = -(c.out[0] + c.out[1]) / 2.0;
    let foot = c.eave + 0.9;
    for k in [-0.24f32, 0.24] {
        let (u0, u1) = (u + k - 0.05, u + k + 0.05);
        b.bar(frame, f, u0, u1, foot, TOP, line - 0.07, line + 0.07, 0);
    }
    let rungs = if fine { 7 } else { 2 };
    for i in 0..=rungs {
        let v = foot + 0.2 + (TOP - foot - 0.3) * i as f32 / rungs as f32;
        let (u0, u1) = (u - 0.22, u + 0.22);
        b.bar(
            frame,
            f,
            u0,
            u1,
            v - 0.1,
            v + 0.1,
            line - 0.03,
            line + 0.03,
            0,
        );
    }
    for d in c.out {
        for k in [-1.6, 1.6] {
            let path = [f.at(u, TOP - 0.1, line), f.at(u + k, c.eave + 0.1, -d)];
            b.pipe(Skin::new(pal.steel, WHITE), &path, 0.014, 3);
        }
    }
}
