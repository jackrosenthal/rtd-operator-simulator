//! Offices at each end of the plaza: One Union Station to the southwest, and
//! IMA Financial Plaza to the northeast.

use std::f32::consts::{FRAC_PI_2, TAU};

use glam::Vec2;

use super::Work;
use crate::kit::{Frame, Skin, WHITE, rgb, skip};
use crate::palette::{Align, Font, Glass, Ink, Text};

/// Glass wall of a story or more.
struct Curtain {
    glass: Glass,
    film: u32,
    /// Glass in front of the floor slabs, its height, and how far the glass
    /// stands out.
    spandrel: u32,
    band: f32,
    proud: f32,
    metal: u32,
    /// Between columns, and between mullions.
    bay: f32,
    pane: f32,
}

const ONE: Curtain = Curtain {
    glass: Glass::Office,
    film: 0x23565c,
    spandrel: 0x3f5b58,
    band: 0.85,
    proud: 0.0,
    metal: 0x3a3632,
    bay: 9.0,
    pane: 1.8,
};
const IMA: Curtain = Curtain {
    glass: Glass::Office,
    film: 0x27302e,
    spandrel: 0x5f7a70,
    band: 1.15,
    proud: 0.4,
    metal: 0x4c3d34,
    bay: 6.75,
    pane: 1.35,
};
const BRONZE: u32 = 0x55483e;
const TAN: u32 = 0xc9b39a;

/// The front's frame turned toward the northeast, whose `u` is `-d`, or
/// toward the southwest, whose `u` is `d`.
fn side(f: &Frame, u: f32, northeast: bool) -> Frame {
    f.moved(u, 0.0, 0.0)
        .turned(if northeast { FRAC_PI_2 } else { -FRAC_PI_2 })
}

/// The four sides of a block `[u0, u1, d0, d1]`, from the plaza around, each
/// with the ends along the side.
fn sides(f: &Frame, [u0, u1, d0, d1]: [f32; 4]) -> [(Frame, [f32; 2]); 4] {
    [
        (f.moved(0.0, 0.0, d1), [u0, u1]),
        (side(f, u1, true), [-d1, -d0]),
        (f.flipped().moved(0.0, 0.0, -d0), [-u1, -u0]),
        (side(f, u0, false), [d0, d1]),
    ]
}

fn curtain(w: &mut Work, g: &Frame, [a, z]: [f32; 2], floors: &[f32], c: &Curtain) {
    let bays = ((z - a) / c.bay).round().max(1.0);
    let bay = (z - a) / bays;
    let count = (bay / c.pane).round().max(1.0);
    let pane = bay / count;
    let slab = Skin::new(w.k.gloss.mat, rgb(c.spandrel));
    let metal = w.iron(c.metal);
    let (low, high) = (floors[0], floors[floors.len() - 1]);
    for s in floors.windows(2) {
        let (v0, v1) = (s[0], s[1]);
        let foot = v0 + c.band;
        let cell = [Vec2::new(bay / 2.0, v1 - v0), Vec2::new(a, v0)];
        w.p.panes(&mut w.b, g, c.glass, [a, z, foot, v1], 0.0, cell);
        if !w.far() {
            let film = Skin::new(w.k.film.mat, rgb(c.film));
            w.b.rect(film, g, a, z, foot, v1, 0.02);
        }
        if c.proud > 0.0 && !w.far() {
            w.b.bar(slab, g, a, z, v0 - 0.1, foot, 0.0, c.proud, skip::BACK);
        } else {
            w.b.rect(slab, g, a, z, v0, foot, 0.01);
        }
        if w.near() {
            for v in [v0, foot, v1 - 0.55] {
                let out = c.proud + 0.06;
                let out = if v < foot + 0.01 { out } else { 0.06 };
                w.b.bar(metal, g, a, z, v - 0.03, v + 0.03, 0.0, out, skip::ENDS);
            }
        }
    }
    if w.near() {
        for i in 0..=(bays * count) as u32 {
            let x = a + pane * i as f32;
            w.b.bar(
                metal,
                g,
                x - 0.03,
                x + 0.03,
                low,
                high,
                0.0,
                0.09,
                skip::CAPS,
            );
        }
    }
    if !w.far() {
        for i in 0..=bays as u32 {
            let x = a + bay * i as f32;
            w.b.bar(metal, g, x - 0.2, x + 0.2, low, high, 0.0, 0.07, skip::CAPS);
        }
    }
}

/// Shop windows behind an arcade, down to the sidewalk.
fn arcade(w: &mut Work, g: &Frame, [a, z]: [f32; 2], [low, high]: [f32; 2], deep: f32, bay: f32) {
    let metal = w.iron(0x2f2b28);
    let n = ((z - a) / bay).round().max(1.0);
    let bay = (z - a) / n;
    let cell = [Vec2::new(bay, high - low), Vec2::new(a, low)];
    w.b.sky = 130;
    w.p.panes(&mut w.b, g, Glass::Shop, [a, z, low, high], -deep, cell);
    if w.near() {
        for i in 0..=(n * 4.0) as u32 {
            let x = a + bay * 0.25 * i as f32;
            w.b.bar(
                metal,
                g,
                x - 0.04,
                x + 0.04,
                low,
                high,
                -deep,
                0.08 - deep,
                skip::CAPS,
            );
        }
        let v = high - 0.9;
        w.b.bar(metal, g, a, z, v, v + 0.08, -deep, 0.08 - deep, skip::ENDS);
    }
    w.b.sky = 255;
    if !w.far() {
        for i in 0..=n as u32 {
            let x = a + bay * i as f32;
            w.b.bar(
                metal,
                g,
                x - 0.28,
                x + 0.28,
                low,
                high,
                -0.9,
                -0.35,
                skip::CAPS,
            );
        }
    }
}

/// Wall `[u0, u1, v0, v1]` with openings where columns meet rows.
fn punched(
    w: &mut Work,
    g: &Frame,
    r: [f32; 4],
    columns: &[[f32; 2]],
    rows: &[[f32; 2]],
    deep: f32,
) {
    let stone = Skin::new(w.k.ashlar.mat, rgb(TAN));
    let [u0, u1, v0, v1] = r;
    if w.far() {
        w.b.rect(stone, g, u0, u1, v0, v1, 0.0);
    }
    let mut x = u0;
    for &[a, z] in columns {
        if !w.far() {
            w.b.rect(stone, g, x, a, v0, v1, 0.0);
        }
        x = z;
        let mut y = v0;
        for &[low, high] in rows {
            let glass = [a, z, low, high];
            let cell = [Vec2::new((z - a).max(2.4), 3.55), Vec2::new(a, low - 0.6)];
            if w.far() {
                w.p.panes(&mut w.b, g, Glass::Dark, glass, 0.02, cell);
                continue;
            }
            w.b.rect(stone, g, a, z, y, low, 0.0);
            y = high;
            w.p.panes(&mut w.b, g, Glass::Dark, glass, -deep, cell);
            let dim = stone.shaded(0.85);
            // The reveal is a box seen from inside.
            let left = Frame {
                r: -g.n,
                n: g.r,
                o: g.at(a, 0.0, 0.0),
                ..*g
            };
            let right = Frame {
                r: g.n,
                n: -g.r,
                o: g.at(z, 0.0, 0.0),
                ..*g
            };
            w.b.rect(dim, &left, 0.0, deep, low, high, 0.0);
            w.b.rect(dim, &right, -deep, 0.0, low, high, 0.0);
            w.b.rect(dim, &g.shelf(0.0, low, 0.0), a, z, 0.0, deep, 0.0);
            let head = g.shelf(0.0, high, 0.0).flipped();
            w.b.rect(dim, &head, -z, -a, 0.0, deep, 0.0);
            let metal = w.iron(0x2f2b28);
            if w.near() {
                let n = ((z - a) / 1.3).round().max(1.0);
                for i in 0..=n as u32 {
                    let x = a + (z - a) / n * i as f32;
                    let d = -deep;
                    w.b.bar(
                        metal,
                        g,
                        x - 0.04,
                        x + 0.04,
                        low,
                        high,
                        d,
                        d + 0.07,
                        skip::CAPS,
                    );
                }
            }
            if deep > 1.0 {
                let rail = Skin::new(w.k.gloss.mat, rgb(IMA.spandrel));
                w.b.bar(rail, g, a, z, low, low + 1.05, 0.02, 0.06, 0);
            }
        }
        if !w.far() {
            w.b.rect(stone, g, a, z, y, v1, 0.0);
        }
    }
    if !w.far() {
        w.b.rect(stone, g, x, u1, v0, v1, 0.0);
    }
}

/// Slab with a pale gray top.
fn roof(w: &mut Work, f: &Frame, [u0, u1, d0, d1]: [f32; 4], [z0, z1]: [f32; 2], color: u32) {
    let s = w.iron(color);
    w.b.bar(s, f, u0, u1, z0, z1, d0, d1, skip::TOP);
    let gravel = Skin::new(w.k.slab.mat, rgb(0xb9b6ae));
    w.b.rect(gravel, &f.shelf(0.0, z1, 0.0), u0, u1, -d1, -d0, 0.0);
}

/// Mechanical floor on a roof.
fn penthouse(w: &mut Work, f: &Frame, r: [f32; 4], z: [f32; 2], color: u32) {
    roof(w, f, r, z, color);
    if w.near() {
        for (g, [a, b]) in sides(f, r) {
            let line = w.iron(color).shaded(0.8);
            let n = ((b - a) / 1.2) as u32;
            for i in 1..n {
                let x = a + (b - a) / n as f32 * i as f32;
                w.b.bar(
                    line,
                    &g,
                    x - 0.02,
                    x + 0.02,
                    z[0],
                    z[1],
                    0.0,
                    0.03,
                    skip::CAPS,
                );
            }
        }
    }
}

pub fn southwest(w: &mut Work, f: &Frame) {
    let block = [-133.5, -91.4, -20.0, 42.8];
    let floors = [4.7, 8.35, 12.0, 15.65, 19.3];
    for (i, (g, [a, z])) in sides(f, block).into_iter().enumerate() {
        curtain(w, &g, [a, z], &floors, &ONE);
        let deep = if i == 1 { 3.0 } else { 0.8 };
        arcade(w, &g, [a, z], [-0.6, 4.0], deep, 9.0);
    }
    let bronze = w.iron(BRONZE);
    roof(w, f, [-135.0, -90.0, -22.0, 44.6], [19.3, 19.9], BRONZE);
    // The canopy runs on past the building toward Wynkoop Street, and the
    // roof folds down to meet the canopy.
    w.b.bar(bronze, f, -135.0, -87.2, 3.95, 4.55, -11.5, 49.0, 0);
    w.b.bar(bronze, f, -94.5, -90.0, 4.55, 19.3, 44.2, 44.6, skip::CAPS);
    w.b.bar(
        bronze,
        f,
        -135.0,
        -130.5,
        4.55,
        19.3,
        44.2,
        44.6,
        skip::CAPS,
    );
    penthouse(w, f, [-121.0, -106.0, -8.0, 28.0], [19.9, 23.4], 0x77736c);

    let g = side(f, -87.2, true);
    let white = Text::new(Font::Sans, 0.62, WHITE)
        .align(Align::Left)
        .ink(Ink::Lit);
    w.p.write(
        &mut w.b,
        &g,
        white,
        [-24.0, 4.62, -0.15],
        "Antero Resources",
    );
    let red = Text::new(Font::Script, 0.55, rgb(0xd8261c))
        .ink(Ink::Lit)
        .align(Align::Center);
    w.p.write(&mut w.b, &g, red, [-31.0, 3.2, -0.4], "Thirsty Lion");
}

pub fn northeast(w: &mut Work, f: &Frame) {
    let floors = [4.5, 8.2, 11.9, 15.6, 19.3];
    let glass = [94.2, 135.5, 11.0, 40.8];
    let [_, _, d0, d1] = glass;
    let wall = d1 - 3.6;

    // Toward the plaza: glass between the end block and a stone wall.
    let g = side(f, glass[0], false);
    curtain(w, &g, [d0, wall], &floors, &IMA);
    arcade(w, &g, [d0, wall], [-0.8, 4.1], 2.4, 6.75);
    let brown = w.iron(IMA.metal);
    w.b.bar(brown, &g, d0 + 1.6, d1 + 1.4, 4.1, 4.5, -2.4, 3.8, 0);
    curtain(w, &g, [wall, d1], &floors[3..], &IMA);
    punched(w, &g, [wall, d1 + 0.02, -1.2, 15.6], &[], &[], 0.0);

    // Toward Wynkoop Street.
    let g = f.moved(0.0, 0.0, d1);
    curtain(w, &g, [98.0, glass[1]], &floors, &IMA);
    arcade(w, &g, [98.0, glass[1]], [-1.5, 4.1], 0.8, 6.25);
    punched(w, &g, [94.2, 98.0, -1.2, 15.6], &[], &[], 0.0);
    curtain(w, &g, [94.2, 98.0], &floors[3..], &IMA);

    // The end block toward the station, and the sides away from the plaza.
    let rows = [[0.4, 3.0], [5.2, 7.5], [8.9, 11.2], [12.6, 14.8]];
    let g = side(f, 87.6, false);
    let r = [-13.0, 11.0, -2.6, 15.6];
    punched(
        w,
        &g,
        [r[0], 4.6, r[2], r[3]],
        &[[-11.0, -9.0], [-6.2, -4.2], [-1.4, 0.6]],
        &rows,
        0.3,
    );
    punched(w, &g, [4.6, r[1], r[2], r[3]], &[[5.8, 8.8]], &rows, 1.5);
    punched(
        w,
        &f.moved(0.0, 0.0, d0),
        [87.6, 94.2, r[2], r[3]],
        &[],
        &[],
        0.0,
    );
    let away = |n: usize, pitch: f32, first: f32| -> Vec<[f32; 2]> {
        let at = |i| first + pitch * i as f32;
        (0..n).map(|i| [at(i), at(i) + 2.6]).collect()
    };
    let g = f.flipped().moved(0.0, 0.0, 13.0);
    punched(
        w,
        &g,
        [-135.5, -87.6, r[2], r[3]],
        &away(9, 5.0, -133.0),
        &rows,
        0.3,
    );
    let g = side(f, 135.5, true);
    punched(
        w,
        &g,
        [-40.5, 13.0, -2.6, 15.6],
        &away(10, 5.2, -38.4),
        &rows,
        0.3,
    );

    // The top floor is glass all around.
    let top = &floors[3..];
    let set = [89.6, 134.5, -11.5, d0];
    let g = side(f, set[0], false);
    curtain(w, &g, [set[2], d0], top, &IMA);
    curtain(w, &f.moved(0.0, 0.0, d0), [set[0], 94.2], top, &IMA);
    curtain(
        w,
        &f.flipped().moved(0.0, 0.0, 11.5),
        [-set[1], -set[0]],
        top,
        &IMA,
    );
    curtain(w, &side(f, set[1], true), [-d1, 11.5], top, &IMA);
    let ledge = Skin::new(w.k.slab.mat, rgb(0xb9b6ae));
    let shelf = f.shelf(0.0, 15.6, 0.0);
    w.b.rect(ledge, &shelf, 87.6, 135.5, -11.0, 13.0, 0.0);
    w.b.rect(ledge, &shelf, 134.0, 135.5, -40.5, -11.0, 0.0);
    roof(w, f, [86.6, 137.0, -14.4, 12.6], [19.3, 19.9], IMA.metal);
    roof(w, f, [92.5, 137.0, 12.6, 42.4], [19.3, 19.9], IMA.metal);
    penthouse(w, f, [107.0, 125.0, -1.0, 29.0], [19.9, 23.1], 0xb3a38c);

    // An oval with the tenant's initials.
    let g = side(f, 94.2, false).moved((wall + d1) / 2.0, 14.2, 0.1);
    let sides = if w.near() { 32 } else { 12 };
    for (size, d, color) in [(1.0, 0.0, 0x24282b), (0.9, 0.02, 0xf2f2ee)] {
        let s = Skin::new(w.k.gloss.mat, rgb(color));
        let at = |i: u32| {
            let (y, x) = (TAU * i as f32 / sides as f32).sin_cos();
            g.at(x * 1.45 * size, y * 0.72 * size, d)
        };
        for i in 0..sides {
            w.b.tri(s, [g.at(0.0, 0.0, d), at(i), at(i + 1)]);
        }
    }
    let ink = Text::new(Font::Sans, 0.7, rgb(0x24282b)).align(Align::Center);
    w.p.write(&mut w.b, &g, ink, [0.0, -0.35, 0.04], "IMA");
}
