//! Brick blocks, storefronts, towers, apartments, and institutions.

use glam::Vec2;
use rtd_core::world::BuildingKind;
use rtd_render::Surface;

use super::Ctx;
use super::district::District;
use super::lot::{Lot, Wall};
use crate::facades::{self, Curtain, Detail, Fill, Grid, Opening, Window, skip_flat};
use crate::kit::{Builder, Color, Frame, Rng, Skin, WHITE, Within, mix, rgb, shade, skip};
use crate::names::{self, Trade};
use crate::palette::{Align, Font, Glass, Ink, Lamp, Text};
use crate::roofs::{self, Flat};

pub const LIMESTONE: Color = rgb(0xe6dcc6);
pub const BUFF: Color = rgb(0xf2e2c4);

/// Brick and mortar tints that vary from building to building.
pub fn brick(rng: &mut Rng, red: f32) -> Skin {
    let k = rng.range(0.86, 1.0);
    let s = if rng.chance(red) {
        Skin::new(
            Surface::BrickRed.into(),
            rng.pick(&[
                WHITE,
                rgb(0xffe9dc),
                rgb(0xeed2c8),
                rgb(0xffd8c4),
                rgb(0xe2c4b8),
            ]),
        )
    } else if rng.chance(0.6) {
        Skin::new(
            Surface::BrickTan.into(),
            rng.pick(&[WHITE, rgb(0xfff0d8), rgb(0xeadcc8)]),
        )
    } else {
        Skin::new(
            Surface::BrickBrown.into(),
            rng.pick(&[WHITE, rgb(0xffe6d6)]),
        )
    };
    s.shaded(k)
}

/// What the street wall has at ground level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Base {
    Shops(Trade),
    /// Tall glass between piers.
    Lobby,
    /// Windows like the floors above, with one entrance.
    Entry,
}

pub struct Block {
    pub wall: Skin,
    /// Skin of alley and side walls.
    pub side: Skin,
    pub trim: Skin,
    pub base: Base,
    pub ground: f32,
    pub story: f32,
    pub grid: Grid,
    /// Steps of the cornice; empty for a plain coping.
    pub cornice: Vec<(f32, f32)>,
    pub dentils: bool,
    pub parapet: f32,
    pub frame: Color,
}

/// Roof deck, parapet, and machines for any flat-roofed building.
pub fn top(c: &Ctx, b: &mut Builder, l: &Lot, wall: Skin, cap: Skin, rise: f32, d: Detail) {
    let z = l.base + l.height;
    let mut rng = l.rng(9);
    let deck = if rng.chance(0.6) {
        Surface::RoofMembrane
    } else {
        Surface::RoofGravel
    };
    let rise = rise.min(l.height * 0.3);
    roofs::flat(
        b,
        &l.poly,
        z,
        &Flat {
            deck: Skin::from(deck).shaded(rng.range(0.7, 1.0)),
            parapet: wall.shaded(0.9),
            cap,
            rise,
            width: 0.3,
            lip: 0.05,
        },
        d,
    );
    if l.area > 60.0 {
        roofs::equipment(b, c.palette, &l.outer, z - rise, &mut rng, d);
    }
}

/// Wall that touches a neighbor: only the part above the neighbor shows.
pub fn party(b: &mut Builder, w: &Wall, skin: Skin, height: f32) -> bool {
    if w.party < 2.0 {
        return false;
    }
    let from = (w.party - 0.5).max(0.0);
    if from < height {
        b.rect(skin, &w.f, 0.0, w.len, from, height, 0.0);
    }
    true
}

pub fn block(c: &Ctx, b: &mut Builder, l: &Lot, s: &Block, d: Detail) {
    let h = l.height;
    let front = l.front;
    for (i, w) in l.walls.iter().enumerate() {
        if party(b, w, s.side, h) {
            continue;
        }
        let street = i == front || w.faces_street();
        let skin = if street { s.wall } else { s.side };
        if w.len < 1.6 {
            b.rect(skin, &w.f, 0.0, w.len, 0.0, h, 0.0);
            continue;
        }
        let lift = if street { w.ground.min(h * 0.3) } else { 0.0 };
        let ground = (lift + s.ground).min(h);
        if lift > 0.02 {
            let foot = Skin::from(Surface::ConcreteWall);
            b.rect(foot, &w.f, 0.0, w.len, 0.0, lift, 0.0);
        }
        let mut rng = l.rng(100 + i as u64);
        if street {
            base(c, b, l, w, s, [lift, ground], i == front, &mut rng, d);
        } else {
            back(c, b, w, skin, [0.0, ground], &mut rng, d);
        }
        let room = h - ground - s.parapet * 0.4;
        let floors = (room / s.story).round().max(0.0) as u32;
        let story = if floors > 0 {
            room / floors as f32
        } else {
            room
        };
        if floors > 0 && room > 2.2 {
            let k = story / s.grid.story;
            let mut g = Grid {
                wall: skin,
                pier_skin: skin,
                story,
                sill: s.grid.sill * k,
                window: s.grid.window * k,
                ..s.grid
            };
            if street {
                g.pier_skin = s.grid.pier_skin;
            } else {
                // Alley walls have fewer, plainer windows.
                g.bay *= 1.35;
                g.pier = g.bay - (s.grid.bay - s.grid.pier) * 0.85;
                g.spandrel_in = 0.01;
                g.lintels = None;
            }
            let v1 = ground + floors as f32 * story;
            facades::grid(
                b,
                c.palette,
                &w.f,
                [0.0, w.len],
                [ground, v1],
                floors,
                &g,
                d,
            );
            b.rect(skin, &w.f, 0.0, w.len, v1, h, 0.0);
        } else {
            b.rect(skin, &w.f, 0.0, w.len, ground, h, 0.0);
        }
        if street && d != Detail::Far {
            if ground < h - 1.0 {
                facades::cornice(
                    b,
                    &w.f,
                    s.trim,
                    [0.0, w.len],
                    ground - 0.12,
                    &[(0.24, 0.07)],
                );
            }
            let total: f32 = s.cornice.iter().map(|c| c.0).sum();
            if total > 0.0 {
                let v = h - total + 0.02;
                facades::cornice(b, &w.f, s.trim, [0.0, w.len], v, &s.cornice);
                if s.dentils && d == Detail::Near {
                    let size = [0.16, 0.2, 0.14];
                    facades::dentils(b, &w.f, s.trim, [0.0, w.len], v - 0.2, size);
                }
            }
        }
    }
    top(c, b, l, s.side, s.trim, s.parapet, d);
}

#[allow(clippy::too_many_arguments)]
fn base(
    c: &Ctx,
    b: &mut Builder,
    l: &Lot,
    w: &Wall,
    s: &Block,
    v: [f32; 2],
    main: bool,
    rng: &mut Rng,
    d: Detail,
) {
    let p = c.palette;
    let f = &w.f;
    let [v0, v1] = v;
    match s.base {
        Base::Shops(trade) if w.len > 4.0 => shops(c, b, w, s.wall, s.trim, v, trade, rng, d),
        Base::Lobby if w.len > 5.0 => {
            let g = Curtain {
                glass: Glass::Shop,
                spandrel: s.trim,
                metal: s.frame,
                bay: 1.8,
                story: v1 - v0,
                band: 0.0,
                fin: 0.08,
                fin_width: 0.07,
            };
            let n = (w.len / 7.5).round().max(1.0);
            let bay = w.len / n;
            for i in 0..n as u32 {
                let u = bay * i as f32;
                let r = [u + 0.45, u + bay - 0.45];
                if d == Detail::Near {
                    let deep = f.moved(0.0, 0.0, -0.9);
                    facades::curtain(b, p, &deep, r, [v0, v1 - 0.5], &g, d);
                    facades::reveal(b, f, s.trim, [r[0], r[1], v0, v1 - 0.5], 0.9);
                } else {
                    facades::curtain(b, p, f, r, [v0, v1 - 0.5], &g, d);
                }
                b.rect(s.trim, f, u, r[0], v0, v1 - 0.5, 0.0);
                b.rect(s.trim, f, r[1], u + bay, v0, v1 - 0.5, 0.0);
            }
            b.rect(s.trim, f, 0.0, w.len, v1 - 0.5, v1, 0.0);
            if main && d != Detail::Far {
                let u = w.len / 2.0;
                let slab = Skin::new(p.paint, s.frame);
                b.bar(slab, f, u - 3.0, u + 3.0, v0 + 3.1, v0 + 3.4, -0.9, 1.7, 0);
                if d == Detail::Near {
                    let under = facades::shelf_down(f, u, v0 + 3.09);
                    b.rect(p.lamp(Lamp::Ceiling), &under, -2.6, 2.6, 0.5, 0.62, 0.0);
                }
                let door = Opening::new(u, 2.0, v0, 2.3, Fill::GlassDoor(s.frame));
                let deep = f.moved(0.0, 0.0, if d == Detail::Near { -0.86 } else { 0.03 });
                let r = [u - 1.0, u + 1.0, v0, v0 + 2.3];
                if let Fill::GlassDoor(color) = door.fill {
                    let win = Window::new(Glass::Shop, color, 2, 1);
                    facades::window(b, p, &deep, r, 0.05, &win, d);
                }
                let _ = l;
            }
        }
        _ => {
            // Windows of the floors above, and an entrance in the middle.
            let open = s.grid.bay - s.grid.pier;
            let n = ((w.len - 2.0 * s.grid.corner) / s.grid.bay)
                .round()
                .max(1.0) as u32;
            let bay = (w.len - 2.0 * s.grid.corner) / n as f32;
            let win = Window {
                recess: s.grid.recess,
                trim: s.grid.lintels,
                ..Window::new(s.grid.glass, s.grid.frame, s.grid.lights, 2)
            };
            let mut o = Vec::new();
            for i in 0..n {
                let u = s.grid.corner + (i as f32 + 0.5) * bay;
                if main && i == n / 2 {
                    let width = 1.5f32.min(open.max(1.2));
                    o.push(Opening::new(
                        u,
                        width,
                        v0 + 0.15,
                        2.4,
                        Fill::GlassDoor(s.frame),
                    ));
                } else {
                    let h = s.grid.window.min(v1 - v0 - 1.1);
                    o.push(Opening::new(u, open, v0 + 0.85, h, Fill::Window(win)));
                }
            }
            facades::punched(b, p, f, s.wall, [0.0, w.len, v0, v1], &o, d);
            if main && d != Detail::Far {
                let u = s.grid.corner + (n / 2) as f32 * bay + bay / 2.0;
                let cloth = rng.pick(&[rgb(0x23402f), rgb(0x5a2027), rgb(0x20304a), rgb(0x2c2c2e)]);
                b.bar(
                    s.trim,
                    f,
                    u - 1.6,
                    u + 1.6,
                    v0,
                    v0 + 0.14,
                    0.0,
                    1.3,
                    skip::BACK,
                );
                facades::awning(
                    b,
                    f,
                    [u - 1.2, u + 1.2],
                    [v0 + 2.6, v0 + 3.3],
                    1.6,
                    [cloth; 2],
                );
            }
        }
    }
}

/// Alley side of the ground floor: a few doors, a dock, and utilities.
fn back(
    c: &Ctx,
    b: &mut Builder,
    w: &Wall,
    skin: Skin,
    [v0, v1]: [f32; 2],
    rng: &mut Rng,
    d: Detail,
) {
    let at = w.ground.max(v0);
    let mut o = Vec::new();
    let gray = rng.pick(&[rgb(0x6d6f70), rgb(0x4c4f4b), rgb(0x7a6a58)]);
    let mut u = rng.range(1.5, 4.0);
    while u < w.len - 1.5 {
        if rng.chance(0.5) {
            let door = Fill::Door {
                color: gray,
                light: false,
            };
            o.push(Opening::new(u, 1.0, at, 2.15, door));
        } else if rng.chance(0.5) && w.len > 9.0 {
            o.push(Opening::new(u + 1.0, 2.7, at, 2.9, Fill::Dock(gray)));
        }
        u += rng.range(5.0, 11.0);
    }
    facades::punched(b, c.palette, &w.f, skin, [0.0, w.len, v0, v1], &o, d);
    if d == Detail::Near && w.len > 5.0 {
        let s = Skin::new(Surface::MetalPainted.into(), rgb(0x9a9c98));
        let u = rng.range(0.6, w.len - 1.4);
        b.bar(
            s,
            &w.f,
            u,
            u + 0.7,
            at + 0.5,
            at + 1.5,
            0.0,
            0.25,
            skip::BACK,
        );
        b.pipe(
            s,
            &[w.f.at(u + 0.35, at + 1.5, 0.1), w.f.at(u + 0.35, v1, 0.1)],
            0.04,
            6,
        );
    }
}

/// Row of storefronts along a wall.
#[allow(clippy::too_many_arguments)]
pub fn shops(
    c: &Ctx,
    b: &mut Builder,
    w: &Wall,
    wall: Skin,
    trim: Skin,
    [v0, v1]: [f32; 2],
    trade: Trade,
    rng: &mut Rng,
    d: Detail,
) {
    let width = if trade == Trade::Large { 40.0 } else { 7.5 };
    let n = (w.len / width).round().max(1.0) as u32;
    let each = w.len / n as f32;
    for i in 0..n {
        let u = each * i as f32;
        shop(
            c,
            b,
            &w.f,
            wall,
            trim,
            [u, u + each],
            [v0, v1],
            trade,
            Rng::new(rng.bits()),
            d,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn shop(
    c: &Ctx,
    b: &mut Builder,
    f: &Frame,
    wall: Skin,
    trim: Skin,
    [u0, u1]: [f32; 2],
    [v0, v1]: [f32; 2],
    trade: Trade,
    mut rng: Rng,
    d: Detail,
) {
    let p = c.palette;
    let side = 0.3;
    let (l, r) = (u0 + side, u1 - side);
    let head = (v0 + (v1 - v0) * 0.74)
        .within(v0 + 2.2, v0 + 3.6)
        .min(v1 - 0.3);
    let frame = rng.pick(&[
        rgb(0x2a2b2d),
        rgb(0x2a2b2d),
        rgb(0x8d9193),
        rgb(0x4a3527),
        rgb(0x284034),
        rgb(0x5c2424),
    ]);
    let kick = 0.45;
    let near = d == Detail::Near;
    // A recessed door between two display windows, or at one end.
    let door = 1.05;
    let mid = match rng.below(3) {
        0 => l + door * 0.5 + 0.1,
        1 => r - door * 0.5 - 0.1,
        _ => (l + r) / 2.0,
    };
    let depth = if near { 0.12 } else { -0.02 };
    b.rect(wall, f, u0, l, v0, head, 0.0);
    b.rect(wall, f, r, u1, v0, head, 0.0);
    if near {
        facades::reveal(b, f, wall, [l, r, v0, head], depth);
    }
    let base = Skin::new(p.paint, shade(frame, 1.15));
    let mut panes = Vec::new();
    for (a, z) in [(l, mid - door / 2.0), (mid + door / 2.0, r)] {
        if z - a > 0.5 {
            b.rect(base, f, a, z, v0, v0 + kick, 0.02 - depth);
            panes.push((a, z));
        }
    }
    for (a, z) in panes {
        let across = ((z - a) / 1.9).round().max(1.0) as u8;
        let win = Window::new(Glass::Shop, frame, across, 1);
        facades::window(b, p, f, [a, z, v0 + kick, head], -depth, &win, d);
    }
    let r_door = [mid - door / 2.0, mid + door / 2.0, v0, v0 + 2.15];
    let win = Window::new(Glass::Shop, frame, 1, 1);
    facades::window(b, p, f, r_door, -depth, &win, d);
    facades::window(
        b,
        p,
        f,
        [r_door[0], r_door[1], r_door[3], head],
        -depth,
        &win,
        d,
    );

    // Sign band.
    b.rect(wall, f, u0, u1, head, v1, 0.0);
    if d == Detail::Far {
        return;
    }
    let (name, kind) = names::shop(&mut rng, trade);
    let band = v1 - head;
    let width = r - l;
    let hue = rng.pick(&[
        rgb(0x1e3a5c),
        rgb(0x7a1f1f),
        rgb(0x1f4a33),
        rgb(0x222326),
        rgb(0xd8a02c),
        rgb(0xe9e4d8),
        rgb(0x5b3a6e),
        rgb(0xb5521e),
        rgb(0x1a6a74),
    ]);
    let light = hue[0] as u32 + hue[1] as u32 + hue[2] as u32 > 450;
    let ink = if light { rgb(0x1f2022) } else { rgb(0xf4efe2) };
    let font = rng.pick(&[
        Font::Sans,
        Font::Poster,
        Font::Poster,
        Font::Script,
        Font::Highway,
    ]);
    let size = (band * 0.42).clamp(0.16, 0.48);
    let m = (l + r) / 2.0;
    let style = rng.below(10);
    let base_v = head + (band - size) / 2.0;
    if style < 4 {
        // Painted board with lamps above.
        let board = Skin::new(p.paint, hue);
        let (a, z) = (base_v - size * 0.45, base_v + size * 1.45);
        b.bar(
            board,
            f,
            l,
            r,
            a.max(head),
            z.min(v1),
            0.0,
            0.07,
            skip::BACK,
        );
        let text = Text::new(font, size, ink);
        p.write_within(b, f, text, [m, base_v, 0.07], width - 0.4, &name);
        if near {
            let n = (width / 2.2).round().max(1.0) as u32;
            for k in 0..n {
                let u = l + width * (k as f32 + 0.5) / n as f32;
                let v = z.min(v1) + 0.12;
                let black = Skin::new(p.paint, rgb(0x232425));
                b.pipe(
                    black,
                    &[
                        f.at(u, v, 0.02),
                        f.at(u, v + 0.18, 0.25),
                        f.at(u, v + 0.02, 0.5),
                    ],
                    0.014,
                    5,
                );
                b.tube(
                    black,
                    f.at(u, v - 0.1, 0.5),
                    f.at(u, v + 0.04, 0.5),
                    0.11,
                    0.04,
                    8,
                    false,
                );
                let lens = facades::shelf_down(f, u, v - 0.09);
                b.rect(p.lamp(Lamp::Warm), &lens, -0.06, 0.06, 0.44, 0.56, 0.0);
            }
        }
    } else if style < 8 {
        // Separate letters, lit after dark.
        let text = Text::new(font, size, if light { WHITE } else { hue }).ink(Ink::Lit);
        p.write_within(b, f, text, [m, base_v, 0.04], width - 0.4, &name);
    } else {
        let lamp = rng.pick(&[
            Lamp::PanelWhite,
            Lamp::PanelRed,
            Lamp::PanelYellow,
            Lamp::PanelBlue,
        ]);
        let ink = if matches!(lamp, Lamp::PanelWhite | Lamp::PanelYellow) {
            rgb(0x1c2a4a)
        } else {
            WHITE
        };
        let (a, z) = (base_v - size * 0.4, base_v + size * 1.4);
        let case = Skin::new(p.paint, rgb(0x55585a));
        b.bar(
            case,
            f,
            l + 0.2,
            r - 0.2,
            a,
            z,
            0.0,
            0.18,
            skip::BACK | skip::FRONT,
        );
        b.rect(p.lamp(lamp), f, l + 0.2, r - 0.2, a, z, 0.18);
        p.write_within(
            b,
            f,
            Text::new(font, size, ink),
            [m, base_v, 0.18],
            width - 0.8,
            &name,
        );
    }
    if rng.chance(0.4) && trade != Trade::Large && trade != Trade::Strip {
        let c0 = rng.pick(&[
            rgb(0x274b3a),
            rgb(0x7b2a2a),
            rgb(0x2b3d5e),
            rgb(0x2d2d2f),
            rgb(0xb8a27a),
        ]);
        let c1 = if rng.chance(0.3) { rgb(0xe8e2d4) } else { c0 };
        facades::awning(b, f, [l, r], [head - 0.5, head + 0.25], 1.2, [c0, c1]);
    } else if rng.chance(0.45) && near {
        // Blade sign.
        let u = l + 0.25;
        let v = (head + 0.1).min(v1 - 0.6);
        let arm = Skin::new(p.paint, rgb(0x232425));
        b.bar(arm, f, u - 0.02, u + 0.02, v + 0.62, v + 0.66, 0.0, 0.95, 0);
        let sign = Frame {
            o: f.at(u, v, 0.52),
            r: -f.n,
            up: f.up,
            n: f.r,
        };
        b.bar(
            Skin::new(p.paint, hue),
            &sign,
            -0.4,
            0.4,
            0.0,
            0.6,
            -0.03,
            0.03,
            0,
        );
        for s in [sign, sign.flipped()] {
            let t = Text::new(font, 0.13, ink);
            p.write_within(b, &s, t, [0.0, 0.24, 0.03], 0.72, kind);
        }
    }
    if near {
        // Hours, and an open sign in the window.
        let t = Text::new(Font::Sans, 0.045, WHITE);
        let at = [r_door[0] + 0.52, v0 + 1.3, 0.05 - depth];
        p.write(b, f, t, at, "Open 10 - 6");
        if rng.chance(0.4) && width > 4.0 {
            let u = if mid > (l + r) / 2.0 {
                l + 0.8
            } else {
                r - 0.8
            };
            let t = Text::new(Font::Script, 0.16, rgb(0xff5a4a)).ink(Ink::Lit);
            p.write(b, f, t, [u, v0 + 2.0, 0.01 - depth], "Open");
        }
        let _ = trim;
    }
}

/// Advertisement painted on brick long ago.
pub fn ghost_sign(c: &Ctx, b: &mut Builder, w: &Wall, v: f32, rng: &mut Rng) {
    let (_, kind) = names::shop(rng, Trade::Industrial);
    let size = (w.len * 0.07).clamp(0.6, 1.5);
    let ink = [235, 228, 210, 110];
    let t = Text::new(Font::Poster, size, ink).align(Align::Center);
    let max = w.len * 0.8;
    c.palette
        .write_within(b, &w.f, t, [w.len / 2.0, v, 0.0], max, &kind.to_uppercase());
}

/// Brick commercial buildings of 1880 to 1920: Lower Downtown's warehouses,
/// and main streets everywhere.
pub fn old_brick(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let wall = brick(&mut rng, 0.85);
    let stone = Skin::new(
        Surface::Stone.into(),
        rng.pick(&[rgb(0xfff2dc), rgb(0xe8d8c4), rgb(0xffe0d0)]),
    );
    let trim = if rng.chance(0.4) {
        wall.shaded(0.9)
    } else {
        stone
    };
    let big = l.area > 700.0;
    let trade = trade_for(l);
    let bay = if big {
        rng.range(3.6, 5.0)
    } else {
        rng.range(2.0, 2.8)
    };
    let mut grid = Grid::new(wall, bay, 4.0);
    grid.pier = bay * if big { 0.32 } else { rng.range(0.42, 0.52) };
    grid.corner = 0.5;
    grid.sill = 0.9;
    grid.window = 2.35;
    grid.recess = 0.24;
    grid.spandrel_in = if big { 0.12 } else { 0.015 };
    grid.lights = if big { 3 } else { 1 };
    grid.frame = rng.pick(&[rgb(0x2b2c2c), rgb(0x3d4a40), rgb(0xd9d4c6), rgb(0x54302a)]);
    grid.glass = if l.kind() == BuildingKind::Apartments {
        Glass::Home
    } else {
        Glass::Office
    };
    grid.sills = Some(stone);
    grid.lintels = rng.chance(0.65).then_some(stone);
    let s = Block {
        wall,
        side: wall.shaded(0.88),
        trim,
        base: Base::Shops(trade),
        ground: 4.6,
        story: 4.1,
        grid,
        cornice: rng
            .pick(&[
                &[(0.2, 0.08), (0.2, 0.16), (0.3, 0.3), (0.12, 0.42)][..],
                &[(0.12, 0.05), (0.12, 0.1), (0.12, 0.15), (0.3, 0.2)][..],
                &[(0.35, 0.12), (0.12, 0.3)][..],
            ])
            .to_vec(),
        dentils: rng.chance(0.6),
        parapet: 0.9,
        frame: grid.frame,
    };
    block(c, b, l, &s, d);
    if d != Detail::Far && l.height > 9.0 && l.area > 250.0 && rng.chance(0.55) {
        let side = l
            .walls
            .iter()
            .enumerate()
            .filter(|(i, w)| *i != l.front && w.len > 12.0 && w.party < l.height - 4.0)
            .map(|(_, w)| w)
            .next();
        if let Some(w) = side {
            ghost_sign(c, b, w, l.height - 2.6, &mut rng);
        }
    }
}

pub fn trade_for(l: &Lot) -> Trade {
    if l.on_street("Colfax") {
        return Trade::Colfax;
    }
    match l.district {
        District::Suburb | District::Midcentury => Trade::Strip,
        _ => Trade::Trendy,
    }
}

/// One-story shops of the 1920s to 1950s, with a stepped or plain parapet.
pub fn small_shop(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let wall = match rng.below(5) {
        0 | 1 => brick(&mut rng, 0.5),
        2 => Skin::new(
            Surface::BrickPainted.into(),
            rng.pick(&[
                WHITE,
                rgb(0x6f8f93),
                rgb(0xc26a4a),
                rgb(0x45484c),
                rgb(0xd9b45c),
            ]),
        ),
        _ => Skin::new(
            Surface::Stucco.into(),
            rng.pick(&[
                WHITE,
                rgb(0xfff4e0),
                rgb(0xe8b890),
                rgb(0xb8c8c4),
                rgb(0xf0d8a8),
            ]),
        ),
    };
    let grid = Grid::new(wall, 3.0, 3.4);
    let ground = if l.height < 7.0 { l.height } else { 4.2 };
    let s = Block {
        wall,
        side: if rng.chance(0.5) {
            wall.shaded(0.9)
        } else {
            Skin::from(Surface::ConcreteBlock)
        },
        trim: Skin::new(Surface::ConcretePanel.into(), WHITE),
        base: Base::Shops(trade_for(l)),
        ground,
        story: 3.4,
        grid,
        cornice: if rng.chance(0.4) {
            vec![(0.18, 0.08)]
        } else {
            vec![]
        },
        dentils: false,
        parapet: 0.6,
        frame: rgb(0x2b2c2c),
    };
    block(c, b, l, &s, d);
}

/// Apartment blocks of 1900 to 1935: Capitol Hill's brick walk-ups.
pub fn old_apartments(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let wall = brick(&mut rng, 0.45);
    let stone = Skin::new(
        Surface::ConcretePanel.into(),
        rng.pick(&[LIMESTONE, BUFF, WHITE]),
    );
    let mut grid = Grid::new(wall, rng.range(2.5, 3.1), 3.15);
    grid.pier = grid.bay - rng.range(1.15, 1.7);
    grid.sill = 0.75;
    grid.window = 1.65;
    grid.recess = 0.14;
    grid.lights = if grid.bay - grid.pier > 1.4 { 2 } else { 1 };
    grid.frame = rng.pick(&[rgb(0xe8e4da), rgb(0xe8e4da), rgb(0x3a3b3a), rgb(0x4c3a2c)]);
    grid.sills = Some(stone);
    grid.lintels = rng.chance(0.5).then_some(stone);
    let s = Block {
        wall,
        side: wall.shaded(0.9),
        trim: stone,
        base: Base::Entry,
        ground: 3.4,
        story: 3.15,
        grid,
        cornice: rng
            .pick(&[
                &[(0.15, 0.06), (0.25, 0.22), (0.1, 0.34)][..],
                &[(0.3, 0.08)][..],
                &[(0.12, 0.05), (0.4, 0.1), (0.14, 0.2)][..],
            ])
            .to_vec(),
        dentils: rng.chance(0.4),
        parapet: 0.8,
        frame: rgb(0x4a3527),
    };
    block(c, b, l, &s, d);
    if d != Detail::Far {
        let w = l.front();
        if w.len > 9.0 {
            let t = Text::new(Font::Poster, 0.32, rgb(0xd8cba8));
            let name = names::apartments(&mut rng).to_uppercase();
            let v = (w.ground + 3.55).min(l.height - 0.5);
            c.palette
                .write_within(b, &w.f, t, [w.len / 2.0, v, 0.02], w.len * 0.6, &name);
        }
        fire_escape(c, b, l, &mut rng, d);
    }
}

fn fire_escape(c: &Ctx, b: &mut Builder, l: &Lot, rng: &mut Rng, d: Detail) {
    if d != Detail::Near || l.height < 9.0 || !rng.chance(0.5) {
        return;
    }
    let Some((_, w)) = l
        .walls
        .iter()
        .enumerate()
        .find(|(i, w)| *i != l.front && w.party < 1.0 && w.len > 7.0)
    else {
        return;
    };
    let s = Skin::new(c.palette.paint, rgb(0x2a2b2c));
    let u = w.len * 0.4;
    let mut v = 3.6;
    while v < l.height - 2.0 {
        b.bar(s, &w.f, u, u + 3.2, v - 0.05, v, 0.0, 1.0, skip::BACK);
        rails(b, &w.f, s, [u, u + 3.2], v, 1.0);
        let to = v + 3.1;
        if to < l.height - 1.0 {
            for side in [0.35, 0.85] {
                b.pipe(
                    s,
                    &[w.f.at(u + 0.4, v, side), w.f.at(u + 2.6, to, side)],
                    0.03,
                    4,
                );
            }
        }
        v += 3.1;
    }
}

/// Railing around a balcony of `depth` meters.
pub fn rails(b: &mut Builder, f: &Frame, s: Skin, [u0, u1]: [f32; 2], v: f32, depth: f32) {
    let side = |b: &mut Builder, g: &Frame, a: f32, z: f32| {
        b.bar(s, g, a, z, v + 1.0, v + 1.06, -0.05, 0.0, skip::ENDS);
        b.bar(s, g, a, z, v + 0.08, v + 0.12, -0.04, -0.01, skip::ENDS);
        let n = ((z - a) / 0.16) as u32;
        for i in 0..=n {
            let u = a + (z - a) * i as f32 / n.max(1) as f32;
            b.rect(s, g, u - 0.012, u + 0.012, v + 0.1, v + 1.02, -0.02);
        }
    };
    side(b, &f.moved(0.0, 0.0, depth), u0, u1);
    let left = Frame {
        o: f.at(u0, 0.0, 0.0),
        r: f.n,
        up: f.up,
        n: -f.r,
    };
    let right = Frame {
        o: f.at(u1, 0.0, 0.0),
        r: -f.n,
        up: f.up,
        n: f.r,
    };
    side(b, &left, 0.0, depth);
    side(b, &right, -depth, 0.0);
}

/// Balcony slab with a railing, and a glass door behind.
pub fn balcony(
    c: &Ctx,
    b: &mut Builder,
    f: &Frame,
    [u0, u1, v]: [f32; 3],
    depth: f32,
    metal: Color,
    d: Detail,
) {
    let slab = Skin::from(Surface::ConcretePanel);
    b.bar(slab, f, u0, u1, v - 0.18, v, 0.0, depth, skip::BACK);
    let s = Skin::new(c.palette.paint, metal);
    match d {
        Detail::Near => rails(b, f, s, [u0, u1], v, depth),
        Detail::Middle => {
            for k in [0.35, 0.65, 1.0] {
                b.rect(s, f, u0, u1, v + k - 0.03, v + k + 0.03, depth);
            }
        }
        Detail::Far => {}
    }
}

/// Tan or brown slabs of the 1950s to 1970s, with balconies.
pub fn slab_apartments(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let wall = brick(&mut rng, 0.25);
    let mut grid = Grid::new(wall, rng.range(3.4, 4.2), 2.85);
    grid.pier = grid.bay * 0.42;
    grid.sill = 0.75;
    grid.window = 1.45;
    grid.lights = 2;
    grid.rail = false;
    grid.frame = rgb(0xb4b8b8);
    grid.recess = 0.08;
    let s = Block {
        wall,
        side: wall,
        trim: Skin::from(Surface::ConcretePanel),
        base: if l.height > 20.0 {
            Base::Lobby
        } else {
            Base::Entry
        },
        ground: 3.4,
        story: 2.85,
        grid,
        cornice: vec![],
        dentils: false,
        parapet: 0.7,
        frame: rgb(0x55585a),
    };
    block(c, b, l, &s, d);
    if d == Detail::Far {
        return;
    }
    let metal = rng.pick(&[rgb(0xd8d6cc), rgb(0x5a5d5e), rgb(0x46645e), rgb(0xe8e4d8)]);
    for w in l.walls.iter().filter(|w| w.party < 2.0 && w.len > 10.0) {
        let n = (w.len / 7.6).floor().max(1.0) as u32;
        for i in 0..n {
            let u = w.len * (i as f32 + 0.5) / n as f32;
            let ground = w.ground + 3.4;
            let floors = ((l.height - ground) / 2.85).round() as u32;
            let story = (l.height - 0.3 - ground) / floors.max(1) as f32;
            for k in 0..floors {
                let v = ground + story * k as f32;
                let win = Window::new(Glass::Home, rgb(0xb4b8b8), 2, 1);
                let r = [u - 1.1, u + 1.1, v + 0.05, v + 2.2];
                facades::window(b, c.palette, &w.f, r, 0.03, &win, d);
                balcony(c, b, &w.f, [u - 1.7, u + 1.7, v], 1.4, metal, d);
            }
        }
    }
}

/// Wood-framed apartments over a concrete ground floor, built since 2005:
/// changing materials, projecting bays, and balconies.
pub fn five_over_one(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let p = c.palette;
    let brick_skin = brick(&mut rng, 0.7);
    let panel = Skin::new(
        Surface::MetalPanel.into(),
        rng.pick(&[WHITE, rgb(0x8c9296), rgb(0x5a5f63), rgb(0xe0d8c8)]),
    );
    let stucco = Skin::new(
        Surface::Stucco.into(),
        rng.pick(&[
            WHITE,
            rgb(0xf8e8c8),
            rgb(0xe0e0dc),
            rgb(0xd0b090),
            rgb(0xb8c0c0),
        ]),
    );
    let wood = Skin::new(Surface::SidingWood.into(), rgb(0xffe8d0));
    let accents = [brick_skin, stucco, panel, wood];
    let frame = rng.pick(&[rgb(0x2c2d2f), rgb(0xd8d8d4), rgb(0x54483c)]);
    let story = 3.1;
    let ground = 4.4;
    let h = l.height;
    let shops = matches!(
        l.district,
        District::Downtown | District::LoDo | District::RiNo | District::BoulderCore
    ) || l.on_street("Colfax")
        || rng.chance(0.3);
    for (i, w) in l.walls.iter().enumerate() {
        if party(b, w, stucco, h) {
            continue;
        }
        if w.len < 2.0 {
            b.rect(brick_skin, &w.f, 0.0, w.len, 0.0, h, 0.0);
            continue;
        }
        let street = i == l.front || w.faces_street();
        let mut r = l.rng(50 + i as u64);
        let lift = w.ground.min(h * 0.25);
        b.rect(
            Skin::from(Surface::ConcreteWall),
            &w.f,
            0.0,
            w.len,
            0.0,
            lift,
            0.0,
        );
        let g1 = (lift + ground).min(h);
        if street && shops && w.len > 5.0 {
            self::shops(
                c,
                b,
                w,
                brick_skin,
                panel,
                [lift, g1],
                trade_for(l),
                &mut r,
                d,
            );
        } else {
            let mut g = Grid::new(brick_skin, 3.6, g1 - lift);
            g.pier = 1.5;
            g.window = 2.2;
            g.sill = 0.9;
            g.lights = 2;
            g.frame = frame;
            facades::grid(b, p, &w.f, [0.0, w.len], [lift, g1], 1, &g, d);
        }
        let floors = ((h - 0.7 - g1) / story).round().max(0.0) as u32;
        if floors == 0 {
            b.rect(stucco, &w.f, 0.0, w.len, g1, h, 0.0);
            continue;
        }
        let story = (h - 0.7 - g1) / floors as f32;
        let n = (w.len / 9.0).round().max(1.0) as u32;
        let seg = w.len / n as f32;
        let first = r.below(2);
        for k in 0..n {
            let (u0, u1) = (seg * k as f32, seg * (k + 1) as f32);
            let forward = (k as usize + first).is_multiple_of(2);
            let skin = if forward {
                brick_skin
            } else {
                accents[1 + r.below(3)]
            };
            let out = if forward && w.len > 14.0 { 0.5 } else { 0.0 };
            // The top floor often changes to a lighter material.
            let cap = if floors > 2 { 1 } else { 0 };
            let f = w.f.moved(0.0, 0.0, out);
            let mut g = Grid::new(skin, if forward { 3.0 } else { 4.5 }, story);
            g.pier = if forward { 1.35 } else { 2.0 };
            g.corner = 0.25;
            g.sill = 0.55;
            g.window = 1.9;
            g.lights = 2;
            g.frame = frame;
            g.recess = 0.1;
            let v = g1 + story * (floors - cap) as f32;
            facades::grid(b, p, &f, [u0, u1], [g1, v], floors - cap, &g, d);
            let mut g2 = Grid {
                wall: panel,
                pier_skin: panel,
                ..g
            };
            g2.frame = frame;
            facades::grid(b, p, &f, [u0, u1], [v, h], cap, &g2, d);
            if out > 0.0 {
                // Ends, top, and soffit of the projecting bay.
                let omit = skip::BACK | skip::FRONT;
                b.bar(skin, &w.f, u0, u1, g1, h, 0.0, out, omit);
            }
            if !forward && d != Detail::Far && seg > 5.0 {
                let m = (u0 + u1) / 2.0;
                for fl in 0..floors {
                    let v = g1 + story * fl as f32;
                    let win = Window::new(Glass::Home, frame, 2, 1);
                    let rect = [m - 1.2, m + 1.2, v + 0.05, v + 2.3];
                    facades::window(b, p, &f, rect, 0.03, &win, d);
                    balcony(c, b, &f, [m - 1.8, m + 1.8, v], 1.3, frame, d);
                }
            }
        }
    }
    top(c, b, l, stucco, panel, 1.0, d);
}

/// Office and apartment towers, and mid-rise offices.
pub fn tower(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let p = c.palette;
    let home = matches!(l.kind(), BuildingKind::Apartments | BuildingKind::Hotel);
    let style = if l.district == District::Downtown || l.height > 45.0 {
        rng.below(6)
    } else {
        2 + rng.below(4)
    };
    let h = l.height;
    let story = if home { 3.1 } else { 3.9 };
    let ground = if h > 30.0 { 6.5 } else { 4.5 };
    let stone = match style {
        0 | 1 => Skin::new(Surface::MetalPanel.into(), rgb(0xd8dcde)),
        2 => Skin::new(
            Surface::Granite.into(),
            rng.pick(&[rgb(0xffe0d4), rgb(0xf4ece4), rgb(0xd8ccc4), WHITE]),
        ),
        3 => Skin::new(
            Surface::ConcretePanel.into(),
            rng.pick(&[WHITE, rgb(0xfff0d8), rgb(0xe8d8c0)]),
        ),
        4 => brick(&mut rng, 0.5),
        _ => Skin::new(
            Surface::ConcretePanel.into(),
            rng.pick(&[rgb(0xf4e4d0), WHITE]),
        ),
    };
    let glass = match style {
        0 => rng.pick(&[Glass::Blue, Glass::Blue, Glass::Green, Glass::Dark]),
        1 => rng.pick(&[Glass::Blue, Glass::Bronze, Glass::Dark]),
        _ if home => Glass::Home,
        2 => rng.pick(&[Glass::Dark, Glass::Bronze, Glass::Blue]),
        _ => rng.pick(&[Glass::Office, Glass::Bronze, Glass::Dark]),
    };
    let metal = rng.pick(&[rgb(0xa8acae), rgb(0x3a3d40), rgb(0x5a4a3a), rgb(0xd0d2d0)]);
    let cur = Curtain {
        glass,
        spandrel: if style == 0 {
            Skin::new(p.paint, mix(metal, rgb(0x30506a), 0.5))
        } else {
            stone
        },
        metal,
        bay: 1.55,
        story,
        band: if style == 0 { 0.9 } else { 1.3 },
        fin: if style == 1 { 0.25 } else { 0.1 },
        fin_width: if style == 1 { 0.12 } else { 0.06 },
    };
    let mut grid = Grid::new(stone, if style == 2 { 3.0 } else { 4.5 }, story);
    grid.glass = glass;
    grid.frame = metal;
    grid.rail = false;
    match style {
        2 => {
            // Deep square windows in stone.
            grid.pier = 1.15;
            grid.sill = 0.75;
            grid.window = 2.1;
            grid.recess = 0.35;
            grid.spandrel_in = 0.06;
        }
        3 => {
            // Vertical piers in front of dark spandrels.
            grid.bay = 1.9;
            grid.pier = 0.62;
            grid.sill = 0.7;
            grid.window = 2.4;
            grid.recess = 0.5;
            grid.spandrel_in = 0.4;
            grid.wall = stone.shaded(0.55);
        }
        5 => {
            // Ribbon windows.
            grid.pier = 0.25;
            grid.corner = 0.8;
            grid.sill = 0.9;
            grid.window = 1.75;
            grid.recess = 0.25;
            grid.spandrel_in = -0.02;
            grid.lights = 3;
        }
        _ => {
            grid.pier = 1.6;
            grid.sill = 0.8;
            grid.window = 1.9;
            grid.lights = 2;
            grid.recess = 0.2;
        }
    }
    let crown = if h > 40.0 { rng.range(3.0, 6.0) } else { 1.2 };
    let floors = (((h - crown - ground) / story).round()).max(1.0) as u32;
    let v1 = h - crown;
    let s = Block {
        wall: stone,
        side: stone,
        trim: stone,
        base: if matches!(l.district, District::Downtown | District::LoDo) && rng.chance(0.35) {
            Base::Shops(Trade::Trendy)
        } else {
            Base::Lobby
        },
        ground,
        story,
        grid,
        cornice: vec![],
        dentils: false,
        parapet: 1.0,
        frame: metal,
    };
    for (i, w) in l.walls.iter().enumerate() {
        let from = if w.party > 2.0 { w.party.min(h) } else { 0.0 };
        if from >= h - 0.5 {
            continue;
        }
        let f = &w.f;
        let street = i == l.front || w.faces_street();
        let lift = w.ground.min(3.0);
        let g1 = lift + ground;
        if from < 2.0 {
            b.rect(stone, f, 0.0, w.len, 0.0, lift, 0.0);
            let mut r = l.rng(100 + i as u64);
            if street {
                base(c, b, l, w, &s, [lift, g1], i == l.front, &mut r, d);
            } else {
                back(c, b, w, stone, [lift, g1], &mut r, d);
            }
        }
        let start = from.max(g1).min(v1);
        if style < 2 {
            facades::curtain(b, p, f, [0.0, w.len], [start, v1], &cur, d);
        } else {
            let k = (v1 - g1) / floors as f32;
            let n = ((v1 - start) / k).round() as u32;
            let g = Grid {
                story: k,
                sill: grid.sill * k / story,
                window: grid.window * k / story,
                ..grid
            };
            let v = (v1 - n as f32 * k).max(start);
            b.rect(stone, f, 0.0, w.len, start, v, 0.0);
            facades::grid(b, p, f, [0.0, w.len], [v, v1], n, &g, d);
        }
        let cap = if style < 2 {
            Skin::new(p.paint, metal)
        } else {
            stone
        };
        b.rect(cap, f, 0.0, w.len, v1, h, skip_flat(d));
        if home && d != Detail::Far && w.len > 9.0 && style != 3 {
            let n = (w.len / 9.0).floor().max(1.0) as u32;
            let k = (v1 - g1) / floors as f32;
            for i in 0..n {
                let u = w.len * (i as f32 + 0.5) / n as f32;
                for fl in 0..floors {
                    let v = g1 + k * fl as f32;
                    if v > from {
                        // Pickets would be too small to see up high.
                        let d = if v > 25.0 { Detail::Middle } else { d };
                        balcony(c, b, f, [u - 1.9, u + 1.9, v], 1.5, metal, d);
                    }
                }
            }
        }
    }
    top(c, b, l, stone, Skin::new(p.paint, metal), 1.0, d);
    if h > 25.0 && l.area > 300.0 && d != Detail::Far {
        // Elevator and machine penthouse.
        let r = l.area.sqrt() * 0.22;
        let q = l.center;
        let axis = l.front().f.r.truncate();
        let f = Frame::facing(q.extend(l.base + h - 1.0), axis.y.atan2(axis.x));
        let s = Skin::new(Surface::MetalPanel.into(), shade(metal, 1.1));
        b.bar(s, &f, -r, r, 0.0, 4.6, -r * 0.7, r * 0.7, skip::BOTTOM);
    }
    if !home && h > 45.0 && d != Detail::Far && rng.chance(0.5) {
        let w = l.front();
        if w.len > 14.0 {
            let (name, _) = names::shop(&mut rng, Trade::Firm);
            let t = Text::new(Font::Sans, 1.9, WHITE).ink(Ink::Lit);
            p.write_within(
                b,
                &w.f,
                t,
                [w.len / 2.0, v1 + crown * 0.3, 0.1],
                w.len * 0.7,
                &name,
            );
        }
    }
}

/// Open parking decks behind spandrel panels.
pub fn parking(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let p = c.palette;
    let boulder = l.district == District::BoulderCore;
    let panel = if boulder || rng.chance(0.25) {
        Skin::new(Surface::BrickRed.into(), rgb(0xfff0e6))
    } else {
        Skin::new(
            Surface::ConcretePanel.into(),
            rng.pick(&[WHITE, rgb(0xf4e8d4)]),
        )
    };
    let trim = Skin::new(
        Surface::ConcretePanel.into(),
        if boulder { rgb(0xf0d4a8) } else { WHITE },
    );
    let rail = Skin::new(
        p.paint,
        if boulder {
            rgb(0x4f9c98)
        } else {
            rgb(0x9da1a2)
        },
    );
    let deck = Skin::from(Surface::ConcreteWall);
    let levels = ((l.height - 1.1) / 3.1).round().max(1.0) as u32;
    let story = (l.height - 1.1) / levels as f32;
    let h = l.height;
    for (i, w) in l.walls.iter().enumerate() {
        if party(b, w, panel, h) {
            continue;
        }
        let f = &w.f;
        if w.len < 2.0 {
            b.rect(panel, f, 0.0, w.len, 0.0, h, 0.0);
            continue;
        }
        let near = d == Detail::Near;
        let depth = if near {
            7.0f32.min(l.area.sqrt() * 0.4)
        } else {
            0.02
        };
        for k in 0..levels {
            let v = story * k as f32;
            let open = [v + if k == 0 { w.ground } else { 1.05 }, v + story - 0.35];
            // What shows inside: the far dark, the ceiling, and lamps.
            b.shaded(30, |b| {
                b.rect(p.void, f, 0.0, w.len, open[0], open[1], -depth);
                if near {
                    let s = facades::shelf_down(f, 0.0, open[1]);
                    b.rect(deck.shaded(0.7), &s, 0.0, w.len, -depth, 0.0, 0.0);
                    let n = (w.len / 9.0).round().max(1.0) as u32;
                    for i in 0..n {
                        let u = w.len * (i as f32 + 0.5) / n as f32;
                        b.rect(
                            p.lamp(Lamp::Ceiling),
                            &s,
                            u - 0.6,
                            u + 0.6,
                            -3.2,
                            -3.0,
                            0.03,
                        );
                    }
                }
            });
            if k > 0 {
                b.bar(
                    panel,
                    f,
                    0.0,
                    w.len,
                    v - 0.35,
                    v + 0.9,
                    -0.2,
                    0.0,
                    skip::ENDS,
                );
                b.bar(
                    trim,
                    f,
                    0.0,
                    w.len,
                    v - 0.42,
                    v - 0.3,
                    0.0,
                    0.05,
                    skip::ENDS | skip::BACK,
                );
                if near {
                    b.bar(
                        rail,
                        f,
                        0.0,
                        w.len,
                        v + 1.08,
                        v + 1.14,
                        -0.12,
                        -0.06,
                        skip::ENDS,
                    );
                }
            }
        }
        b.bar(panel, f, 0.0, w.len, h - 1.45, h, -0.2, 0.0, skip::ENDS);
        b.bar(
            trim,
            f,
            0.0,
            w.len,
            h - 1.5,
            h - 1.36,
            0.0,
            0.05,
            skip::ENDS | skip::BACK,
        );
        if near {
            b.bar(
                rail,
                f,
                0.0,
                w.len,
                h + 0.12,
                h + 0.18,
                -0.12,
                -0.06,
                skip::ENDS,
            );
        }
        let n = (w.len / 8.0).round().max(1.0) as u32;
        for k in 0..=n {
            let u = (w.len * k as f32 / n as f32).within(0.35, w.len - 0.35);
            b.bar(
                panel,
                f,
                u - 0.35,
                u + 0.35,
                0.0,
                h - 1.0,
                -0.4,
                0.03,
                skip::CAPS,
            );
        }
        if i == l.front && d != Detail::Far && w.len > 9.0 {
            let u = w.len * 0.5 / n as f32;
            let v = w.ground + 2.75;
            let blue = Skin::new(p.paint, rgb(0x1f4e9c));
            b.bar(blue, f, u - 1.6, u + 1.6, v, v + 0.8, 0.0, 0.12, skip::BACK);
            let t = Text::new(Font::Sans, 0.42, WHITE).ink(Ink::Lit);
            p.write(b, f, t, [u, v + 0.19, 0.12], "PARKING");
        }
    }
    let deck_z = l.base + h - 1.1;
    b.floor(Skin::from(Surface::ConcreteRoad), &l.poly, deck_z, true);
}

/// Museums, courts, libraries, and offices of the city, in pale stone.
pub fn civic(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let old = rng.chance(0.55);
    let wall = if old {
        Skin::new(
            Surface::Stone.into(),
            rng.pick(&[rgb(0xfff4e0), rgb(0xf0e6d8)]),
        )
    } else {
        rng.pick(&[
            Skin::new(Surface::ConcretePanel.into(), rgb(0xfff2dc)),
            Skin::new(Surface::BrickTan.into(), WHITE),
            Skin::new(Surface::BrickRed.into(), rgb(0xffe8dc)),
        ])
    };
    let mut grid = Grid::new(wall, if old { 3.4 } else { 4.2 }, 4.3);
    grid.pier = grid.bay * 0.45;
    grid.window = 2.5;
    grid.sill = 0.9;
    grid.recess = 0.32;
    grid.spandrel_in = if old { 0.16 } else { 0.03 };
    grid.lights = 2;
    grid.glass = Glass::Office;
    grid.frame = rgb(0x3a3a38);
    let s = Block {
        wall,
        side: wall,
        trim: Skin::new(Surface::ConcretePanel.into(), LIMESTONE),
        base: if l.height > 14.0 && !old {
            Base::Lobby
        } else {
            Base::Entry
        },
        ground: 4.6,
        story: 4.3,
        grid,
        cornice: if old {
            vec![(0.25, 0.1), (0.3, 0.25), (0.15, 0.4)]
        } else {
            vec![(0.3, 0.06)]
        },
        dentils: old,
        parapet: 0.9,
        frame: rgb(0x3a3a38),
    };
    block(c, b, l, &s, d);
}

/// Brick schools and clinics with banks of windows.
pub fn school(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let wall = brick(&mut rng, 0.6);
    let mut grid = Grid::new(wall, 5.2, 3.9);
    grid.pier = 1.4;
    grid.sill = 0.95;
    grid.window = 2.1;
    grid.lights = 4;
    grid.recess = 0.2;
    grid.glass = Glass::Office;
    grid.frame = rng.pick(&[rgb(0xd8d8d2), rgb(0x3c4650), rgb(0x6a4a34)]);
    let stone = Skin::new(Surface::ConcretePanel.into(), LIMESTONE);
    grid.sills = Some(stone);
    let s = Block {
        wall,
        side: wall,
        trim: stone,
        base: Base::Entry,
        ground: 3.9,
        story: 3.9,
        grid,
        cornice: vec![(0.25, 0.05)],
        dentils: false,
        parapet: 0.7,
        frame: grid.frame,
    };
    block(c, b, l, &s, d);
}

/// Low offices and clinics around the suburbs: bands of brick or stucco, and
/// dark glass.
pub fn suburban_office(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let wall = match rng.below(3) {
        0 => brick(&mut rng, 0.4),
        1 => Skin::new(
            Surface::Stucco.into(),
            rng.pick(&[WHITE, rgb(0xf4dcc0), rgb(0xd8d4cc)]),
        ),
        _ => Skin::new(
            Surface::ConcretePanel.into(),
            rng.pick(&[WHITE, rgb(0xf0e0cc)]),
        ),
    };
    let mut grid = Grid::new(wall, 4.8, 3.8);
    grid.pier = rng.range(0.4, 1.8);
    grid.sill = 0.85;
    grid.window = 1.9;
    grid.lights = 3;
    grid.rail = false;
    grid.recess = 0.25;
    grid.glass = rng.pick(&[Glass::Dark, Glass::Bronze, Glass::Blue, Glass::Green]);
    let s = Block {
        wall,
        side: wall,
        trim: wall.shaded(1.1),
        base: if l.height > 9.0 {
            Base::Lobby
        } else {
            Base::Entry
        },
        ground: 4.0,
        story: 3.8,
        grid,
        cornice: vec![(0.35, 0.08)],
        dentils: false,
        parapet: 1.0,
        frame: rgb(0x3a3c3e),
    };
    block(c, b, l, &s, d);
}

/// The University of Colorado: Lyons sandstone under red tile.
pub fn sandstone(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let wall = Skin::new(
        Surface::Stone.into(),
        rng.pick(&[rgb(0xffd9bc), rgb(0xf8cfae), rgb(0xffe2c8)]),
    );
    let stone = Skin::new(Surface::ConcretePanel.into(), LIMESTONE);
    let mut grid = Grid::new(wall, 3.4, 3.7);
    grid.pier = 1.9;
    grid.sill = 0.9;
    grid.window = 1.9;
    grid.lights = 2;
    grid.recess = 0.28;
    grid.frame = rgb(0x4a3a2e);
    grid.glass = Glass::Office;
    grid.sills = Some(stone);
    grid.lintels = Some(stone);
    let cover = roofs::cover(&l.outer);
    let half = cover.as_ref().map_or(0.0, |r| {
        r.iter().map(|r| r.half.min_element()).fold(0.0, f32::max)
    });
    let pitch = 0.42;
    let rise = (half * pitch).min(l.height * 0.35);
    let eave = l.height - rise;
    for (i, w) in l.walls.iter().enumerate() {
        if party(b, w, wall, eave) {
            continue;
        }
        if w.len < 2.2 {
            b.rect(wall, &w.f, 0.0, w.len, 0.0, eave, 0.0);
            continue;
        }
        let lift = w.ground.min(2.0);
        b.rect(wall, &w.f, 0.0, w.len, 0.0, lift, 0.0);
        let floors = ((eave - lift) / 3.7).round().max(1.0) as u32;
        let story = (eave - lift) / floors as f32;
        let g = Grid { story, ..grid };
        let s = Block {
            wall,
            side: wall,
            trim: stone,
            base: Base::Entry,
            ground: story,
            story,
            grid: g,
            cornice: vec![],
            dentils: false,
            parapet: 0.0,
            frame: rgb(0x4a3a2e),
        };
        let v = lift + story;
        let mut r = l.rng(100 + i as u64);
        base(c, b, l, w, &s, [lift, v], i == l.front, &mut r, d);
        facades::grid(
            b,
            c.palette,
            &w.f,
            [0.0, w.len],
            [v, eave],
            floors - 1,
            &g,
            d,
        );
    }
    let z = l.base + eave;
    match cover {
        Some(rects) => {
            let tile = Skin::new(Surface::RoofTile.into(), rgb(0xffe6da));
            for (i, r) in rects.iter().enumerate() {
                let s = roofs::Pitched {
                    roof: tile,
                    gable: wall,
                    trim: Skin::new(c.palette.paint, rgb(0x5a4636)),
                    pitch: pitch.min(rise / r.half.min_element().max(0.1)),
                    overhang: 0.6,
                    hip: i % 2 == 0,
                };
                roofs::pitched(b, &r.along(), z, &s, d);
            }
        }
        None => top(c, b, l, wall, stone, 0.8, d),
    }
}

/// Canopies on posts: gas stations, carports, and picnic shelters.
pub fn canopy(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let z = l.base + l.height;
    let gas = l.area > 90.0;
    let color = if gas {
        rng.pick(&[rgb(0xe8e8e4), rgb(0xc8d8e8), rgb(0xf0e0b0)])
    } else {
        rgb(0x8a8478)
    };
    let s = Skin::new(Surface::MetalPainted.into(), color);
    let thick = if gas { 0.9 } else { 0.25 };
    b.slab(s, &l.poly, z - thick, z);
    if gas {
        let band = Skin::new(
            c.palette.paint,
            rng.pick(&[rgb(0xb02a2a), rgb(0x1f5a9c), rgb(0x2c7a4a), rgb(0xd87a1e)]),
        );
        b.band(band, &crate::kit::inset(&l.outer, -0.02), z - 0.6, z - 0.3);
    }
    let (o, axis, half) = crate::kit::bounding_box(&l.outer);
    let inset = (half * 0.25).min(Vec2::splat(1.5));
    let n = (half.x * 2.0 / 7.0).ceil().max(1.0) as u32;
    for i in 0..=n {
        let x = -(half.x - inset.x) + 2.0 * (half.x - inset.x) * i as f32 / n as f32;
        for y in [-(half.y - inset.y), half.y - inset.y] {
            let q = o + axis * x + axis.perp() * y;
            let a = q.extend(l.base);
            b.tube(s.shaded(0.8), a, a.with_z(z - thick), 0.11, 0.11, 8, false);
            if gas && d == Detail::Near {
                let f = Frame::ground(q.extend(z - thick - 0.01), 0.0);
                let under = Frame {
                    up: -f.up,
                    n: -f.n,
                    ..f
                };
                b.rect(
                    c.palette.lamp(Lamp::Ceiling),
                    &under,
                    0.8,
                    1.3,
                    -0.25,
                    0.25,
                    0.0,
                );
            }
        }
    }
}
