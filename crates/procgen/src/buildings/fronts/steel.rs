//! Parts of modern fronts: ribbon windows, folded walls, canopies, sun
//! screens, and what stands on the roof.

use glam::Vec2;
use serde::Deserialize;

use super::{Along, Elevation, Finish, Span, Tone};
use crate::facades::Detail;
use crate::kit::{Builder, Frame, Skin, WHITE, rgb, skip};
use crate::palette::Glass;

/// Rows of windows between bars; the wall shows between the rows.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ribbon {
    #[serde(default)]
    u: Span,
    /// Reach of the upright bars.
    v: [f32; 2],
    /// Bottoms of the rows.
    sills: Vec<f32>,
    h: f32,
    glass: Glass,
    bays: u32,
    bar: Tone,
    /// Width and depth of the upright bars.
    fin: [f32; 2],
    /// Height of the vent at the foot of every second window.
    #[serde(default)]
    vent: f32,
}

/// Flat stretch of a wall which leans, between two lines given by height and
/// distance out.  Seen from the street, `from` lies below.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fold {
    #[serde(default)]
    u: Span,
    from: [f32; 2],
    to: [f32; 2],
    /// Metal or masonry; glass without.
    finish: Option<Finish>,
    /// Bays between ribs.
    bays: u32,
    /// Width and depth of the ribs.
    rib: [f32; 2],
    bar: Tone,
    /// Closes the notch between the fold and the wall at both ends.
    ends: Option<Finish>,
    /// Closes both ends of the wedge behind a fold which leans back.
    wedge: Option<Finish>,
}

/// Round bars or poles from one height and distance out to another.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rod {
    at: Along,
    from: [f32; 2],
    to: [f32; 2],
    /// Shift to the right between the ends.
    #[serde(default)]
    lean: f32,
    r: f32,
    finish: Finish,
}

/// Box before, behind, or above the wall.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    #[serde(default)]
    u: Span,
    v: [f32; 2],
    out: [f32; 2],
    finish: Finish,
    /// Splits the box into rows of machines along and across the front.
    #[serde(default = "single")]
    grid: [u32; 2],
}

fn single() -> [u32; 2] {
    [1, 1]
}

/// Railing with wire mesh or glass, e.g., on a balcony.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rail {
    at: Along,
    w: f32,
    v: f32,
    #[serde(default)]
    out: f32,
    bar: Tone,
    #[serde(default)]
    glass: bool,
    /// Meters between upright bars, which take the place of the mesh.
    #[serde(default)]
    pitch: Option<f32>,
}

/// Flag of the United States on a pole.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flag {
    at: Along,
    /// Foot and top of the pole.
    v: [f32; 2],
    out: f32,
}

/// Hipped or gabled roof.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hip {
    #[serde(default)]
    u: Span,
    /// Eaves and ridge.
    v: [f32; 2],
    out: [f32; 2],
    finish: Finish,
    /// Whether the ends stand upright, for walls with gables.
    #[serde(default)]
    gabled: bool,
    /// Round dormers on the front.
    dormers: Along,
}

/// Low triangle over a door, `rise` high above `v`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gable {
    at: Along,
    w: f32,
    v: f32,
    rise: f32,
    out: f32,
    finish: Finish,
}

/// Level grid of slats.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grille {
    #[serde(default)]
    u: Span,
    v: [f32; 2],
    out: [f32; 2],
    step: f32,
    /// Width of a slat.
    bar: f32,
    finish: Finish,
}

/// Glass roof in a metal frame.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Canopy {
    #[serde(default)]
    u: Span,
    v: f32,
    out: [f32; 2],
    bays: u32,
    bar: Tone,
}

impl Elevation<'_> {
    pub fn ribbon(&self, b: &mut Builder, s: &Ribbon) {
        let (f, p) = (&self.f, self.c.palette);
        let [u0, u1] = s.u.on(self.len);
        let bay = (u1 - u0) / s.bays as f32;
        for &v in &s.sills {
            let room = Vec2::new(bay * 2.0, 3.2f32.max(s.h + 0.6));
            let origin = Vec2::new(u0, v - 0.8);
            p.panes(b, f, s.glass, [u0, u1, v, v + s.h], 0.02, [room, origin]);
        }
        if self.d == Detail::Far {
            return;
        }
        let bar = self.paint(s.bar);
        let [w, deep] = s.fin;
        for i in 0..=s.bays {
            let u = (u0 + i as f32 * bay).clamp(u0 + w / 2.0, u1 - w / 2.0);
            let omit = if self.near() {
                skip::BACK | skip::CAPS
            } else {
                !skip::FRONT
            };
            b.bar(
                bar,
                f,
                u - w / 2.0,
                u + w / 2.0,
                s.v[0],
                s.v[1],
                0.0,
                deep,
                omit,
            );
        }
        for &v in &s.sills {
            for v in [v, v + s.h] {
                b.rect(bar, f, u0, u1, v - 0.03, v + 0.03, 0.035);
            }
            if s.vent > 0.0 && self.near() {
                for i in (1..s.bays).step_by(2) {
                    let u = u0 + i as f32 * bay;
                    let v = v + s.vent;
                    b.rect(bar, f, u, u + bay, v - 0.045, v + 0.045, 0.035);
                }
            }
        }
    }

    pub fn fold(&self, b: &mut Builder, s: &Fold) {
        let p = self.c.palette;
        let [u0, u1] = s.u.on(self.len);
        let ([v0, d0], [v1, d1]) = (s.from, s.to);
        let rise = Vec2::new(d1 - d0, v1 - v0);
        let up = (self.f.n * rise.x + self.f.up * rise.y).normalize();
        let f = Frame {
            o: self.f.at(0.0, v0, d0),
            up,
            n: self.f.r.cross(up),
            ..self.f
        };
        let h = rise.length();
        match s.finish {
            Some(s) => b.rect(self.skin(s), &f, u0, u1, 0.0, h, 0.0),
            None => {
                let room = Vec2::new((u1 - u0) / s.bays as f32 * 2.0, 3.0);
                let origin = Vec2::new(u0, -0.4);
                p.panes(b, &f, Glass::Office, [u0, u1, 0.0, h], 0.0, [room, origin]);
            }
        }
        if let (Some(ends), true) = (s.ends, d0.min(d1) < 0.0) {
            let ends = self.skin(ends);
            let notch = [[v0, d0], [v1, d1], [v1, 0.0], [v0, 0.0]];
            let left = notch.map(|[v, d]| self.f.at(u0, v, d));
            let right = notch.map(|[v, d]| self.f.at(u1, v, d));
            b.quad(ends, left);
            b.quad(ends, [right[3], right[2], right[1], right[0]]);
        }
        if let Some(wedge) = s.wedge {
            let wedge = self.skin(wedge);
            let at = |u: f32| [[v0, d0], [v0, d1], [v1, d1]].map(|[v, d]| self.f.at(u, v, d));
            let ([a, z, top], [c, d, up]) = (at(u0), at(u1));
            b.tri(wedge, [z, a, top]);
            b.tri(wedge, [c, d, up]);
        }
        if self.d == Detail::Far {
            return;
        }
        let bar = self.paint(s.bar);
        let [w, deep] = s.rib;
        for i in 0..=s.bays {
            let u = u0 + (u1 - u0) * i as f32 / s.bays as f32;
            let u = u.clamp(u0 + w / 2.0, u1 - w / 2.0);
            let omit = if self.near() {
                skip::BACK | skip::CAPS
            } else {
                !skip::FRONT
            };
            b.bar(bar, &f, u - w / 2.0, u + w / 2.0, 0.0, h, 0.0, deep, omit);
        }
    }

    pub fn rods(&self, b: &mut Builder, s: &Rod) {
        let sides = if self.near() { 6 } else { 3 };
        for u in s.at.centers(self.len) {
            let from = self.f.at(u, s.from[0], s.from[1]);
            let to = self.f.at(u + s.lean, s.to[0], s.to[1]);
            b.tube(self.skin(s.finish), from, to, s.r, s.r, sides, false);
        }
    }

    pub fn block(&self, b: &mut Builder, s: &Block) {
        let [u0, u1] = s.u.on(self.len);
        let ([v0, v1], [d0, d1]) = (s.v, s.out);
        if self.d == Detail::Far && (u1 - u0) * (v1 - v0) * (d1 - d0) < 6.0 {
            return;
        }
        let skin = self.skin(s.finish);
        let [n, m] = s.grid;
        if n * m == 1 || !self.near() {
            b.bar(skin, &self.f, u0, u1, v0, v1, d0, d1, 0);
            return;
        }
        let (w, h) = ((u1 - u0) / n as f32, (d1 - d0) / m as f32);
        for i in 0..n * m {
            let (u, d) = (u0 + (i % n) as f32 * w, d0 + (i / n) as f32 * h);
            let omit = skip::BOTTOM;
            b.bar(skin, &self.f, u, u + w * 0.7, v0, v1, d, d + h * 0.7, omit);
        }
    }

    pub fn rail(&self, b: &mut Builder, s: &Rail) {
        let bar = self.paint(s.bar);
        for u in s.at.centers(self.len) {
            let (a, z) = (u - s.w / 2.0, u + s.w / 2.0);
            let f = self.f.moved(0.0, s.v, s.out);
            b.bar(bar, &f, a, z, 1.0, 1.06, 0.0, 0.05, 0);
            if !self.near() {
                continue;
            }
            b.bar(bar, &f, a, z, 0.08, 0.12, 0.0, 0.05, 0);
            let palette = self.c.palette;
            match s.pitch {
                Some(pitch) => {
                    let ends = [f.at(a, 0.12, 0.025), f.at(z, 0.12, 0.025)];
                    palette.pickets(b, s.bar.0, ends, 0.88, pitch);
                }
                None => {
                    let fill = if s.glass {
                        palette.clear
                    } else {
                        palette.chain_link
                    };
                    b.rect(fill, &f, a, z, 0.12, 1.0, 0.025);
                }
            }
            let n = (s.w / 1.1).ceil();
            for i in 0..=n as u32 {
                let u = a + (s.w - 0.04) * i as f32 / n;
                b.bar(bar, &f, u, u + 0.04, 0.0, 1.0, 0.0, 0.04, skip::CAPS);
            }
        }
    }

    pub fn flag(&self, b: &mut Builder, s: &Flag) {
        let p = self.c.palette;
        for u in s.at.centers(self.len) {
            let foot = self.f.at(u, s.v[0], s.out);
            let top = self.f.at(u, s.v[1], s.out);
            b.tube(p.steel, foot, top, 0.05, 0.03, 6, false);
            if !self.near() {
                continue;
            }
            const N: u32 = 6;
            let (w, h) = (2.4, 1.3);
            let at = |t: f32, v: f32| {
                let wave = (t * 7.0).sin() * 0.14 * t;
                self.f
                    .at(u + w * t, s.v[1] - 0.15 - h * v - 0.2 * t * t, s.out + wave)
            };
            let [red, white, blue] = [0xb22234, 0xf4f2ec, 0x3c3b6e].map(|c| p.flat(rgb(c)));
            for i in 0..N * 13 {
                let (x, y) = (i % N, i / N);
                let canton = y < 7 && x * 5 < N * 2;
                let skin = [red, white][(y % 2) as usize];
                let skin = if canton { blue } else { skin };
                let t = |x: u32| x as f32 / N as f32;
                let v = |y: u32| y as f32 / 13.0;
                let q = [
                    at(t(x), v(y + 1)),
                    at(t(x + 1), v(y + 1)),
                    at(t(x + 1), v(y)),
                    at(t(x), v(y)),
                ];
                b.quad(skin, q);
                b.quad(skin, [q[1], q[0], q[3], q[2]]);
            }
        }
    }

    pub fn hip(&self, b: &mut Builder, s: &Hip) {
        let skin = self.skin(s.finish);
        let [u0, u1] = s.u.on(self.len);
        let ([low, top], [d0, d1]) = (s.v, s.out);
        let run = (d1 - d0) / 2.0;
        let ridge = (d0 + d1) / 2.0;
        let at = |u: f32, v: f32, d: f32| self.f.at(u, v, d);
        let end = if s.gabled { 0.0 } else { run };
        let (a, z) = (at(u0 + end, top, ridge), at(u1 - end, top, ridge));
        let [sw, se] = [u0, u1].map(|u| at(u, low, d1));
        let [nw, ne] = [u0, u1].map(|u| at(u, low, d0));
        b.quad(skin, [sw, se, z, a]);
        b.quad(skin, [ne, nw, a, z]);
        b.tri(skin, [se, ne, z]);
        b.tri(skin, [nw, sw, a]);
        if self.d == Detail::Far {
            return;
        }
        let trim = self.paint(Tone(rgb(0xe4ddcc)));
        for u in s.dormers.centers(self.len) {
            // The dormer's front stands a quarter of the way up the slope.
            let (v, d) = (low + (top - low) * 0.25, d1 - run * 0.25);
            let c = at(u, v + 0.35, d);
            b.tube(trim, c, c - self.f.n * run * 0.4, 0.75, 0.75, 12, true);
            b.disc(self.c.palette.void, c + self.f.n * 0.02, self.f.n, 0.45, 12);
        }
    }

    pub fn gable(&self, b: &mut Builder, s: &Gable) {
        let skin = self.skin(s.finish);
        for u in s.at.centers(self.len) {
            let rim = |k: f32, d: f32| {
                let half = s.w / 2.0 * k;
                let low = s.v + s.rise * (1.0 - k) * 0.35;
                [(u - half, low), (u + half, low), (u, low + s.rise * k)]
                    .map(|(u, v)| self.f.at(u, v, d))
            };
            let (wall, edge, inner) = (rim(1.0, 0.0), rim(1.0, s.out), rim(0.68, s.out));
            b.tri(skin.shaded(0.8), rim(0.68, s.out * 0.5));
            for i in 0..3 {
                let j = (i + 1) % 3;
                b.quad(skin, [edge[i], edge[j], inner[j], inner[i]]);
                b.quad(skin, [wall[i], wall[j], edge[j], edge[i]]);
            }
        }
    }

    pub fn grille(&self, b: &mut Builder, s: &Grille) {
        let f = &self.f;
        let skin = self.skin(s.finish);
        let [u0, u1] = s.u.on(self.len);
        let ([v0, v1], [d0, d1]) = (s.v, s.out);
        if !self.near() {
            // The slats blur into a plate.
            b.bar(skin.shaded(0.8), f, u0, u1, v0, v1, d0, d1, 0);
            return;
        }
        let n = ((d1 - d0) / s.step).round().max(1.0);
        for i in 0..=n as u32 {
            let d = d0 + (d1 - d0 - s.bar) * i as f32 / n;
            b.bar(skin, f, u0, u1, v0, v1, d, d + s.bar, 0);
        }
        let n = ((u1 - u0) / s.step).round().max(1.0);
        for i in 0..=n as u32 {
            let u = u0 + (u1 - u0 - s.bar) * i as f32 / n;
            b.bar(skin, f, u, u + s.bar, v0, v1, d0, d1, 0);
        }
    }

    pub fn canopy(&self, b: &mut Builder, s: &Canopy) {
        let f = &self.f;
        let [u0, u1] = s.u.on(self.len);
        let [d0, d1] = s.out;
        let bar = self.paint(s.bar);
        let glass = Skin::new(self.c.palette.frosted, WHITE);
        let lid = Frame {
            o: f.at(0.0, s.v, 0.0),
            up: -f.n,
            n: f.up,
            ..*f
        };
        b.rect(glass, &lid, u0, u1, -d1, -d0, 0.03);
        b.bar(bar, f, u0, u1, s.v - 0.1, s.v + 0.04, d1 - 0.08, d1, 0);
        if !self.near() {
            return;
        }
        b.bar(bar, f, u0, u1, s.v - 0.1, s.v + 0.02, d0, d0 + 0.08, 0);
        for i in 0..=s.bays {
            let u = u0 + (u1 - u0 - 0.06) * i as f32 / s.bays as f32;
            b.bar(bar, f, u, u + 0.06, s.v - 0.08, s.v + 0.02, d0, d1, 0);
        }
    }
}
