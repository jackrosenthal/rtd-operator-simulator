//! Ground floor of the middle blocks: grooved stone on a granite plinth,
//! arched windows, and entrances between lamp standards.

use glam::{Vec2, Vec3};

use super::center::{MIDDLE, OUT, OUTER, PANEL, PIER, STRIP};
use super::masonry::{flat, flat_holed, reveal, segmental, solid, sweep, trace};
use super::sides::{FACE, REAR, SIDE, SIDE_WINDOWS, WINDOW};
use super::skins::{COURSE, FIRST};
use super::{BACK, FRONT, Work};
use crate::kit::{Frame, Rng, Skin, rgb, skip};

const TOP: f32 = 6.0;
const PLINTH: f32 = 1.15;

#[derive(Clone, Copy)]
struct Opening {
    u: f32,
    half: f32,
    sill: f32,
    spring: f32,
    rise: f32,
    door: bool,
}

const fn window(u: f32) -> Opening {
    Opening {
        u,
        half: 1.1,
        sill: 1.9,
        spring: 4.35,
        rise: 0.4,
        door: false,
    }
}

const fn broad(u: f32) -> Opening {
    Opening {
        half: 1.2,
        sill: 1.7,
        ..window(u)
    }
}

const fn entrance(u: f32) -> Opening {
    Opening {
        u,
        half: 1.52,
        sill: 0.0,
        spring: 4.2,
        rise: 0.55,
        door: true,
    }
}

const fn french(u: f32) -> Opening {
    Opening {
        half: 1.2,
        sill: 0.0,
        door: true,
        ..window(u)
    }
}

impl Opening {
    fn ring(&self, grow: f32, n: usize) -> Vec<Vec2> {
        segmental(
            self.u,
            self.half + grow,
            self.sill,
            self.spring,
            self.rise + grow * 0.4,
            n,
        )
    }

    fn crown(&self) -> f32 {
        self.spring + self.rise
    }
}

pub fn build(w: &mut Work, f: &Frame) {
    let front = f.moved(0.0, 0.0, FRONT);
    let rear = f.flipped().moved(0.0, 0.0, BACK);
    for (g, street) in [(front, true), (rear, false)] {
        let mid: Vec<Opening> = [-6.03, 0.0, 6.03]
            .map(|u| if street { window(u) } else { french(u) })
            .into();
        wall(w, &g, [-MIDDLE, MIDDLE], &mid);
        let strip = g.moved(0.0, 0.0, STRIP);
        let pier = g.moved(0.0, 0.0, OUT);
        for s in [-1.0f32, 1.0] {
            let span = |a: f32, z: f32| [(s * a).min(s * z), (s * a).max(s * z)];
            let door = if street {
                entrance(s * PANEL)
            } else {
                window(s * PANEL)
            };
            wall(w, &strip, span(MIDDLE, PIER[0]), &[]);
            wall(w, &pier, span(PIER[0], PIER[1]), &[door]);
            wall(w, &strip, span(PIER[1], OUTER), &[]);
            for (u, d0, d1) in [(MIDDLE, 0.0, STRIP), (PIER[0], STRIP, OUT)] {
                jog(w, &g, s, u, d0, d1, false);
            }
            jog(w, &g, s, PIER[1], STRIP, OUT, true);
            jog(w, &g, s, OUTER, -1.0, STRIP, true);
            if street {
                standards(w, &pier, s * PANEL);
            }
        }
    }
    for s in [-1.0f32, 1.0] {
        for (g, turn) in [
            (f.moved(0.0, 0.0, FACE), s),
            (f.flipped().moved(0.0, 0.0, -REAR), -s),
        ] {
            let ends = [turn * OUTER, turn * SIDE];
            wall(
                w,
                &g,
                [ends[0].min(ends[1]), ends[0].max(ends[1])],
                &[broad(turn * WINDOW)],
            );
        }
        let flank = Frame {
            o: f.at(s * SIDE, 0.0, 0.0),
            r: f.n * -s,
            up: f.up,
            n: f.r * s,
        };
        let ends = [s * -FACE, s * -REAR];
        let [a, b, c, d] = SIDE_WINDOWS.map(|d| s * -d);
        let holes = [broad(a), french(b), french(c), broad(d)];
        wall(
            w,
            &flank,
            [ends[0].min(ends[1]), ends[0].max(ends[1])],
            &holes,
        );
    }
    if !w.far() {
        // The plinth's rounded cap.
        let half = [
            (MIDDLE, FRONT),
            (MIDDLE, FRONT + STRIP),
            (PIER[0], FRONT + STRIP),
            (PIER[0], FRONT + OUT),
            (PIER[1], FRONT + OUT),
            (PIER[1], FRONT + STRIP),
            (OUTER, FRONT + STRIP),
            (OUTER, FACE),
            (SIDE, FACE),
            (SIDE, 12.0),
        ];
        let gaps = [PANEL - 1.52, PANEL + 1.52];
        for s in [-1.0f32, 1.0] {
            let place = |p: &[(f32, f32)]| super::center::sided(f, s, p);
            let cap = [
                (0.13, PLINTH - 0.2),
                (0.15, PLINTH - 0.14),
                (0.13, PLINTH - 0.04),
                (0.0, PLINTH + 0.03),
            ];
            let before: Vec<_> = half[..4]
                .iter()
                .copied()
                .chain([(gaps[0], FRONT + OUT)])
                .collect();
            let after: Vec<_> = [(gaps[1], FRONT + OUT)]
                .into_iter()
                .chain(half[4..].iter().copied())
                .collect();
            for p in [before, after] {
                sweep(&mut w.b, w.k.base, &place(&p), &cap);
                sweep(
                    &mut w.b,
                    w.k.base,
                    &place(&p),
                    &[(0.13, -0.3), (0.13, PLINTH - 0.2)],
                );
            }
        }
        let path = trace(f, &[(-MIDDLE, FRONT), (MIDDLE, FRONT)]);
        sweep(
            &mut w.b,
            w.k.base,
            &path,
            &[(0.13, -0.3), (0.13, PLINTH - 0.1), (0.0, PLINTH + 0.03)],
        );
    }
}

/// Stone under the canopy, lit by what the paving reflects.
fn warm(s: Skin) -> Skin {
    Skin::new(s.mat, rgb(0xfff0dc))
}

/// Short return between two planes of the front.
fn jog(w: &mut Work, g: &Frame, s: f32, u: f32, d0: f32, d1: f32, outward: bool) {
    let path = if outward {
        [(u, d1), (u, d0)]
    } else {
        [(u, d0), (u, d1)]
    };
    let path = super::center::sided(g, s, &path);
    let cut = w.fine();
    super::masonry::courses(&mut w.b, warm(w.k.banded), &path, [PLINTH, TOP], cut);
    sweep(&mut w.b, w.k.base, &path, &[(0.0, -0.3), (0.0, PLINTH)]);
}

/// Wall from the ground to the canopy.
fn wall(w: &mut Work, f: &Frame, [a, z]: [f32; 2], openings: &[Opening]) {
    let n = if w.near() { 12 } else { 6 };
    let stone = warm(w.k.ashlar);
    let deep = -0.055;
    let mut outline = vec![Vec2::new(a, -0.3), Vec2::new(a, TOP)];
    let mut holes = Vec::new();
    // Doors cut through the foot of the wall.
    let mut foot = vec![Vec2::new(a, -0.3)];
    let mut sorted = openings.to_vec();
    sorted.sort_by(|p, q| p.u.total_cmp(&q.u));
    for o in &sorted {
        if o.door {
            let ring = o.ring(0.0, n);
            foot.push(Vec2::new(o.u - o.half, -0.3));
            foot.extend(ring[2..].iter().rev());
            foot.push(Vec2::new(o.u + o.half, -0.3));
        } else {
            holes.push(o.ring(0.0, n));
        }
    }
    foot.extend([Vec2::new(z, -0.3), Vec2::new(z, TOP), Vec2::new(a, TOP)]);
    outline.clear();
    outline.extend(foot);
    if w.fine() {
        flat_holed(&mut w.b, stone.shaded(0.5), f, &outline, &holes, deep);
        blocks(w, f, [a, z], &sorted);
    } else {
        let stone = warm(w.k.banded);
        flat_holed(&mut w.b, stone, f, &outline, &holes, 0.0);
    }
    if w.near() {
        fans(w, f, &sorted);
    }
    for o in &sorted {
        let ring = o.ring(0.0, n);
        if o.door {
            reveal(&mut w.b, stone.shaded(0.8), f, &ring, [-0.6, 0.0]);
            w.b.bar(
                w.k.base,
                f,
                o.u - o.half,
                o.u + o.half,
                -0.3,
                0.02,
                -0.7,
                0.05,
                skip::BACK,
            );
            doors(w, f, o);
        } else {
            reveal(&mut w.b, stone.shaded(0.8), f, &ring, [-0.5, 0.0]);
            pane(w, f, o);
        }
    }
}

/// Courses of blocks in front of the joints.
fn blocks(w: &mut Work, f: &Frame, [a, z]: [f32; 2], openings: &[Opening]) {
    const JOINT: f32 = 0.05;
    let stone = warm(w.k.ashlar);
    let mut k = 0;
    loop {
        let top = FIRST + k as f32 * COURSE;
        k += 1;
        let (v0, v1) = ((top - COURSE).max(PLINTH), (top - JOINT).min(TOP));
        if top > TOP + COURSE {
            break;
        }
        if v1 - v0 < 0.04 {
            continue;
        }
        let mut u = a;
        let mut cuts: Vec<[f32; 2]> = openings
            .iter()
            .filter(|o| v1 > o.sill - 0.02 && v0 < o.crown() + 0.95)
            .map(|o| {
                let fan = v1 > o.spring + 0.02;
                let grow = if fan {
                    fan_half(o, (v0 + v1) / 2.0)
                } else {
                    o.half
                };
                [o.u - grow, o.u + grow]
            })
            .collect();
        cuts.push([z, z]);
        for [c0, c1] in cuts {
            // Ends at the corners of the wall meet the next wall's.
            w.b.bar(stone, f, u, c0, v0, v1, -0.055, 0.0, skip::BACK);
            u = c1;
        }
    }
}

/// Fanned stones over each opening, and sills.
fn fans(w: &mut Work, f: &Frame, openings: &[Opening]) {
    for o in openings {
        fan(w, f, o);
        if !o.door {
            w.b.bar(
                w.k.carved,
                f,
                o.u - o.half - 0.1,
                o.u + o.half + 0.1,
                o.sill - 0.2,
                o.sill,
                -0.3,
                0.12,
                skip::BACK,
            );
        }
    }
}

/// Half width of the fanned stones at a height.
fn fan_half(o: &Opening, v: f32) -> f32 {
    o.half + 0.3 + (v - o.spring).max(0.0) * 0.32
}

/// Wedge-shaped stones over an opening, every other one taller.
fn fan(w: &mut Work, f: &Frame, o: &Opening) {
    let n: i32 = if o.half > 1.4 { 11 } else { 9 };
    // The wedges aim at one point below the opening.
    let c = Vec2::new(o.u, o.spring - o.half * 1.35);
    let arc = |x: f32| {
        let r = (o.half * o.half + o.rise * o.rise) / (2.0 * o.rise);
        o.spring + o.rise - r + (r * r - (x * o.half).powi(2)).max(0.0).sqrt()
    };
    for i in 0..n {
        let x = |k: f32| 2.0 * k / n as f32 - 1.0;
        let (x0, x1) = (x(i as f32), x(i as f32 + 1.0));
        let mid = (i - n / 2).abs();
        let top = o.crown()
            + if mid == 0 {
                0.92
            } else if mid % 2 == 0 {
                0.8
            } else {
                0.62
            };
        let low = |x: f32| Vec2::new(o.u + x * o.half, arc(x));
        let high = |x: f32| {
            let p = low(x);
            let d = p - c;
            p + d * ((top - p.y) / d.y.max(0.1))
        };
        let gap = Vec2::new(0.012, 0.0);
        let ring = [low(x0) + gap, low(x1) - gap, high(x1) - gap, high(x0) + gap];
        let out = if mid == 0 { 0.07 } else { 0.0 };
        let tone = 0.95 + 0.07 * ((i * 7) % 3) as f32 / 2.0;
        solid(
            &mut w.b,
            warm(w.k.ashlar).shaded(tone),
            f,
            &ring,
            [-0.055, out],
        );
    }
}

/// Window with dark sashes.
fn pane(w: &mut Work, f: &Frame, o: &Opening) {
    let d = -0.36;
    let ring = o.ring(0.0, 10);
    if w.near() {
        flat(&mut w.b, w.k.pane, f, &ring, d);
        room(w, f, o, d - 0.02);
    } else {
        flat(&mut w.b, w.k.lit, f, &ring, d);
    }
    if w.far() {
        return;
    }
    let bar = w.iron(0x23282a);
    let (a, z) = (o.u - o.half, o.u + o.half);
    let rail = |w: &mut Work, v0: f32, v1: f32, out: f32| {
        w.b.bar(
            bar,
            f,
            a,
            z,
            v0,
            v1,
            d - 0.02,
            d + out,
            skip::BACK | skip::ENDS,
        );
    };
    rail(w, o.sill, o.sill + 0.12, 0.07);
    rail(w, o.spring - 0.75, o.spring - 0.66, 0.08);
    for u in [a, z - 0.09] {
        w.b.bar(
            bar,
            f,
            u,
            u + 0.09,
            o.sill,
            o.spring + 0.05,
            d - 0.02,
            d + 0.07,
            skip::BACK,
        );
    }
    w.b.bar(
        bar,
        f,
        o.u - 0.045,
        o.u + 0.045,
        o.sill,
        o.crown(),
        d - 0.02,
        d + 0.06,
        skip::BACK,
    );
    let inner = o.ring(-0.08, 10);
    let outer = o.ring(0.0, 10);
    rim(w, f, &outer, &inner, d + 0.06, 0x23282a);
}

fn rim(w: &mut Work, f: &Frame, outer: &[Vec2], inner: &[Vec2], d: f32, color: u32) {
    let s = w.iron(color);
    for i in 0..outer.len() {
        let k = (i + 1) % outer.len();
        let q = [outer[i], outer[k], inner[k], inner[i]].map(|p| f.at(p.x, p.y, d));
        w.b.quad(s, q);
    }
}

/// What shows of the bars and lobbies on the ground floor: paneled walls,
/// shelves or a second door, and globes.
fn room(w: &mut Work, f: &Frame, o: &Opening, d: f32) {
    const DEEP: f32 = 3.6;
    let (a, z) = (o.u - o.half - 0.7, o.u + o.half + 0.7);
    let top = o.crown() + 0.25;
    let back = d - DEEP;
    let old = std::mem::replace(&mut w.b.sky, 50);
    let (wall, dim) = (w.k.plaster, w.k.recess);
    let (wood, brown) = (w.iron(0x3a2417), w.iron(0x6b4c33));
    w.b.rect(wall, f, a, z, 0.0, top, back);
    for (s, u) in [(1.0f32, a), (-1.0, z)] {
        let g = Frame {
            o: f.at(u, 0.0, d),
            r: f.n * -s,
            up: f.up,
            n: f.r * s,
        };
        let (g0, g1) = if s > 0.0 { (0.0, DEEP) } else { (-DEEP, 0.0) };
        w.b.rect(dim, &g, g0, g1, 0.0, top, 0.0);
        w.b.rect(wood, &g, g0, g1, 0.0, 1.15, 0.02);
    }
    let floor = [(a, back), (z, back), (z, d), (a, d)];
    let [p, q, r, s] = floor.map(|(u, d)| f.at(u, 0.03, d));
    w.b.quad(brown, [s, r, q, p]);
    w.b.quad(dim, floor.map(|(u, d)| f.at(u, top, d)));
    w.b.bar(wood, f, a, z, 0.0, 1.15, back, back + 0.06, skip::BACK);
    if o.door {
        // Doors into the great hall.
        w.b.bar(
            wood,
            f,
            o.u - 1.15,
            o.u + 1.15,
            0.0,
            2.75,
            back,
            back + 0.1,
            skip::BACK,
        );
        for u in [o.u - 1.0, o.u + 0.06] {
            w.b.rect(w.k.curtain, f, u, u + 0.94, 0.5, 2.55, back + 0.11);
        }
    } else {
        for v in [1.75, 2.25, 2.75] {
            w.b.bar(
                wood,
                f,
                a + 0.3,
                z - 0.3,
                v,
                v + 0.05,
                back,
                back + 0.3,
                skip::BACK,
            );
            let mut rng = Rng::at(o.u, v);
            let mut u = a + 0.36;
            while u < z - 0.42 {
                let color = rng.pick(&[0x5a3a18, 0x24402c, 0x7a5a2a, 0x8a8f8c, 0x5c1c18]);
                let h = rng.range(0.2, 0.36);
                w.b.bar(
                    w.iron(color),
                    f,
                    u,
                    u + 0.08,
                    v + 0.05,
                    v + 0.05 + h,
                    back + 0.1,
                    back + 0.18,
                    skip::BACK,
                );
                u += rng.range(0.1, 0.17);
            }
        }
    }
    for (u, back) in [(o.u - o.half * 0.5, 1.3), (o.u + o.half * 0.55, 2.5)] {
        let c = f.at(u, top - 1.15, d - back);
        w.b.tube(wood, c, c + f.up * 1.15, 0.012, 0.012, 3, false);
        w.b.sphere(w.k.globe, c, 0.13, 8);
    }
    w.b.sky = old;
}

/// Oak doors with glass under a fan light.
fn doors(w: &mut Work, f: &Frame, o: &Opening) {
    let d = -0.52;
    let (a, z) = (o.u - o.half, o.u + o.half);
    let head = 2.75;
    let ring = segmental(o.u, o.half, 0.0, o.spring, o.rise, 10);
    let glass = if w.near() { w.k.pane } else { w.k.lit };
    flat(&mut w.b, glass, f, &ring, d);
    if w.near() {
        room(w, f, o, d - 0.02);
    }
    if w.far() {
        return;
    }
    let wood = w.iron(0x4b2f1c);
    let bar = |w: &mut Work, u0: f32, u1: f32, v0: f32, v1: f32, out: f32| {
        w.b.bar(wood, f, u0, u1, v0, v1, d - 0.02, d + out, skip::BACK);
    };
    let outer = o.ring(0.0, 10);
    let inner = o.ring(-0.14, 10);
    for i in 1..outer.len() {
        let k = (i + 1) % outer.len();
        let q = [outer[i], outer[k], inner[k], inner[i]].map(|p| f.at(p.x, p.y, d + 0.1));
        w.b.quad(wood, q);
    }
    bar(w, a, z, head, head + 0.22, 0.14);
    let leaves = if o.half > 1.4 { 3 } else { 2 };
    let wide = 2.0 * o.half / leaves as f32;
    for i in 0..leaves {
        let u = a + i as f32 * wide;
        bar(w, u, u + 0.13, 0.02, head, 0.1);
        bar(w, u + wide - 0.13, u + wide, 0.02, head, 0.1);
        bar(w, u + 0.13, u + wide - 0.13, 0.02, 0.62, 0.08);
        bar(w, u + 0.13, u + wide - 0.13, head - 0.2, head, 0.08);
        bar(
            w,
            u + wide / 2.0 - 0.02,
            u + wide / 2.0 + 0.02,
            head + 0.2,
            o.crown() - 0.1,
            0.07,
        );
        if w.near() {
            let brass = w.iron(0xb08a45);
            w.b.tube(
                brass,
                f.at(u + 0.2, 0.95, d + 0.15),
                f.at(u + 0.2, 1.4, d + 0.15),
                0.015,
                0.015,
                6,
                true,
            );
        }
    }
}

/// Iron lamp standards with three globes, on both sides of an entrance.
fn standards(w: &mut Work, f: &Frame, u: f32) {
    if w.far() {
        return;
    }
    let iron = w.iron(0x1f2826);
    let sides = if w.near() { 14 } else { 6 };
    for s in [-1.0f32, 1.0] {
        let g = f.moved(u + s * 2.25, 0.0, 0.75);
        let post = [
            (0.27, 0.0),
            (0.27, 0.1),
            (0.22, 0.14),
            (0.2, 0.3),
            (0.13, 0.42),
            (0.15, 0.5),
            (0.1, 0.6),
            (0.075, 0.9),
            (0.09, 0.96),
            (0.065, 1.02),
            (0.05, 2.45),
            (0.08, 2.5),
            (0.05, 2.56),
            (0.045, 2.9),
            (0.1, 2.96),
            (0.06, 3.0),
        ];
        w.b.lathe(iron, g.o, &post, sides);
        for (x, y) in [(0.0f32, 3.16f32), (-0.36, 2.86), (0.36, 2.86)] {
            let c = g.at(x, y, 0.0);
            w.b.sphere(w.k.globe, c, 0.165, sides);
            if x != 0.0 && w.near() {
                let arm: Vec<Vec3> = [(0.0, 2.52), (0.6, 2.42), (1.0, 2.55), (1.0, 2.7)]
                    .map(|(t, v)| g.at(x * t, v, 0.0))
                    .into();
                w.b.pipe(iron, &arm, 0.022, 6);
            }
        }
        w.glow(g.at(0.0, 2.95, 0.3), 3600.0, 120.0, 11.0);
    }
}
