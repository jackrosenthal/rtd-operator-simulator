//! Warehouses, big stores, strip malls, motels, and churches.

use glam::Vec2;
use rtd_core::world::Roof;
use rtd_render::Surface;

use super::Ctx;
use super::alley;
use super::commercial::{LIMESTONE, brick, cladding, coping, party, top, trade_for};
use super::district::District;
use super::lot::Lot;
use super::storefront::{self, Tenant, shops};
use crate::facades::{self, Curtain, Detail, Fill, Opening, Window};
use crate::kit::{
    Builder, Color, Frame, Joints, Skin, WHITE, Within, bounding_box, contains, rgb, skip,
};
use crate::names::{self, Trade};
use crate::palette::{Align, Font, Glass, Ink, Lamp, Text};
use crate::roofs::{self, Pitched};

/// Concrete tilt-up or steel sheds, with docks behind and an office corner.
pub fn warehouse(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let p = c.palette;
    let steel = l.area < 1500.0 && rng.chance(0.5);
    let wall = if steel {
        Skin::new(
            Surface::MetalCorrugated.into(),
            rng.pick(&[WHITE, rgb(0xe8dcc4), rgb(0x9cb0bc), rgb(0xc8b494)]),
        )
    } else if l.district == District::RiNo && rng.chance(0.6) || rng.chance(0.2) {
        brick(&mut rng, 0.8)
    } else {
        Skin::new(
            Surface::ConcretePanel.into(),
            rng.pick(&[WHITE, rgb(0xf4e8d4), rgb(0xe0e0dc), rgb(0xf0dcc4)]),
        )
    };
    let wall = l.walled(wall);
    let stripe = Skin::new(
        p.matte,
        rng.pick(&[
            rgb(0x5c7484),
            rgb(0x8c5a44),
            rgb(0x6c7468),
            rgb(0xa49478),
            rgb(0x44546c),
        ]),
    );
    let h = l.height;
    let mut clad = cladding(&mut l.rng(12), wall);
    if steel {
        clad.joints = Joints::None;
    } else if wall.mat == Surface::ConcretePanel.into() {
        clad.joints = Joints::TiltUp;
    }
    for (i, w) in l.walls.iter().enumerate() {
        let d = w.detail(d);
        if party(b, w, wall, h) {
            continue;
        }
        let wall = wall.clad(clad, w.ground);
        let front = i == l.front;
        let mut r = l.rng(300 + i as u64);
        let lift = w.ground.min(1.4);
        let mut o = Vec::new();
        if front && w.len > 10.0 {
            let u = w.len * r.pick(&[0.12, 0.5, 0.88]);
            let u = u.within(4.2, w.len - 4.2);
            o.push(Opening::new(
                u,
                1.9,
                lift,
                2.3,
                Fill::GlassDoor(rgb(0x303234)),
            ));
            let win = Window::new(Glass::Blue, rgb(0x8c9092), 2, 1);
            for s in [-2.6, 2.6] {
                o.push(Opening::new(u + s, 2.4, lift + 0.8, 1.7, Fill::Window(win)));
            }
        } else if w.len > 14.0 && r.chance(0.8) {
            let n = (w.len / 4.6) as u32;
            let color = r.pick(&[rgb(0xd8d8d2), rgb(0x8c9294), rgb(0x9c4438)]);
            for k in 0..n {
                let u = w.len * (k as f32 + 0.5) / n as f32;
                if r.chance(0.7) {
                    o.push(Opening::new(u, 2.6, lift + 1.1, 2.8, Fill::Dock(color)));
                }
            }
        }
        if !front && w.len > 6.0 {
            let door = Fill::Door {
                color: rgb(0x5c6064),
                light: false,
            };
            o.push(Opening::new(w.len - 1.2, 1.0, lift, 2.15, door));
        }
        facades::punched(b, p, &w.f, wall, [0.0, w.len, 0.0, h], &o, d);
        if d == Detail::Far {
            continue;
        }
        b.rect(stripe, &w.f, 0.0, w.len, h - 1.5, h - 0.9, 0.006);
        if d == Detail::Near && !w.faces_street() {
            alley::fittings(c, b, w, wall, [lift, h], &o, None, r);
        }
        if d == Detail::Near {
            let black = Skin::from(Surface::Rubber);
            for q in o.iter().filter(|q| matches!(q.fill, Fill::Dock(_))) {
                for u in [q.u0 + 0.15, q.u1 - 0.15] {
                    b.bar(
                        black,
                        &w.f,
                        u - 0.14,
                        u + 0.14,
                        q.v0 - 0.45,
                        q.v0 - 0.05,
                        0.0,
                        0.13,
                        skip::BACK,
                    );
                }
                facades::wall_lamp(b, p, &w.f, q.u1 + 0.35, q.v1 + 0.3, rgb(0x55585a));
            }
        }
        if front && w.len > 16.0 {
            let (name, _) = names::shop(&mut r, Trade::Industrial);
            let t = Text::new(Font::Sans, 0.75, stripe.color);
            let v = h - 2.6;
            p.write_within(b, &w.f, t, [w.len / 2.0, v, 0.02], w.len * 0.6, &name);
        }
    }
    top(c, b, l, wall, Skin::new(p.steel, WHITE), 0.6, d);
}

/// Name and color of a big store.
pub fn store(l: &Lot) -> (String, Color) {
    let mut rng = l.rng(600);
    let hue = rng.pick(&[
        rgb(0x9c2a22),
        rgb(0x1f4a86),
        rgb(0x2c6a3c),
        rgb(0xc86a1c),
        rgb(0x5a3a78),
    ]);
    (names::shop(&mut rng, Trade::Large).0, hue)
}

/// Supermarkets and home centers: blank block, and a tall stucco entrance.
pub fn big_box(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let p = c.palette;
    let block = Skin::new(
        Surface::ConcreteBlock.into(),
        rng.pick(&[rgb(0xfff0dc), rgb(0xf0d8bc), rgb(0xe8e4dc)]),
    );
    let stucco = Skin::new(
        Surface::Stucco.into(),
        rng.pick(&[WHITE, rgb(0xffe4c0), rgb(0xf4f0e4), rgb(0xe8c8a0)]),
    );
    let (name, hue) = store(l);
    let h = l.height;
    for (i, w) in l.walls.iter().enumerate() {
        let d = w.detail(d);
        if party(b, w, block, h) {
            continue;
        }
        let f = &w.f;
        if i != l.front || w.len < 14.0 {
            b.rect(block, f, 0.0, w.len, 0.0, 1.2, 0.0);
            b.rect(stucco, f, 0.0, w.len, 1.2, h, 0.0);
            if d != Detail::Far {
                let n = (w.len / 9.0).round().max(1.0) as u32;
                for k in 0..=n {
                    let u = (w.len * k as f32 / n as f32).within(0.4, w.len - 0.4);
                    b.bar(
                        block,
                        f,
                        u - 0.4,
                        u + 0.4,
                        0.0,
                        h - 0.8,
                        0.0,
                        0.18,
                        skip::BACK,
                    );
                }
                b.bar(stucco, f, 0.0, w.len, h - 0.5, h, 0.0, 0.1, skip::BACK);
            }
            continue;
        }
        let half = (w.len * 0.16).clamp(6.0, 13.0);
        let m = w.len / 2.0;
        let tall = h + 2.2;
        for r in [[0.0, m - half], [m + half, w.len]] {
            b.rect(block, f, r[0], r[1], 0.0, 1.2, 0.0);
            b.rect(stucco, f, r[0], r[1], 1.2, h, 0.0);
            // Shallow bays with awnings.
            let n = ((r[1] - r[0]) / 7.0).round().max(1.0) as u32;
            let each = (r[1] - r[0]) / n as f32;
            for k in 0..n {
                let u = r[0] + each * (k as f32 + 0.5);
                if d != Detail::Far {
                    let a = [u - each * 0.32, u + each * 0.32];
                    b.bar(block, f, a[0], a[1], 1.2, 3.4, 0.0, 0.05, skip::BACK);
                    facades::awning(b, f, a, [3.2, 4.2], 1.1, [hue; 2]);
                }
            }
        }
        let v = f.moved(0.0, 0.0, 1.6);
        let cur = Curtain {
            glass: Glass::Shop,
            spandrel: stucco,
            metal: rgb(0x3a3c3e),
            bay: 1.8,
            story: 3.6,
            band: 0.0,
            fin: 0.07,
            fin_width: 0.07,
        };
        let lift = w.ground.min(1.0);
        facades::curtain(
            b,
            p,
            &v,
            [m - half + 1.2, m + half - 1.2],
            [lift, 3.7],
            &cur,
            d,
        );
        for u in [m - half, m + half - 1.2] {
            b.bar(stucco, f, u, u + 1.2, 0.0, 3.7, 0.0, 1.6, skip::BACK);
        }
        b.bar(stucco, f, m - half, m + half, 3.7, tall, -1.0, 1.6, 0);
        if d != Detail::Far {
            b.bar(
                stucco.shaded(1.1),
                f,
                m - half - 0.2,
                m + half + 0.2,
                tall,
                tall + 0.5,
                -1.2,
                1.85,
                0,
            );
        }
        let t = Text::new(Font::Sans, 1.35, hue).ink(Ink::Lit);
        let at = [m, 3.7 + (tall - 3.7) * 0.38, 1.6];
        p.write_within(b, f, t, at, half * 1.7, &name);
    }
    top(c, b, l, stucco, stucco, 1.0, d);
}

/// Salt for the shops of a strip mall, by wall.
const STRIP: u64 = 400;

fn strip_trade(l: &Lot) -> Trade {
    match trade_for(l) {
        Trade::Trendy => Trade::Strip,
        t => t,
    }
}

/// Who rents the shops along the front of a strip mall.
pub fn strip_tenants(l: &Lot) -> Vec<Tenant> {
    let rng = l.rng(STRIP + l.front as u64);
    storefront::tenants(l, l.front(), strip_trade(l), rng)
}

/// Row of shops behind a covered walk.
pub fn strip_mall(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let p = c.palette;
    let stucco = Skin::new(
        Surface::Stucco.into(),
        rng.pick(&[
            WHITE,
            rgb(0xffe8c8),
            rgb(0xf0d0a8),
            rgb(0xe4dcd0),
            rgb(0xe8b898),
        ]),
    );
    let base = if rng.chance(0.5) {
        brick(&mut rng, 0.6)
    } else {
        Skin::new(Surface::Stone.into(), rgb(0xffecd4))
    };
    let h = l.height;
    let trade = strip_trade(l);
    let mut built = l.rng(12);
    let clad = cladding(&mut built, stucco);
    for (i, w) in l.walls.iter().enumerate() {
        let d = w.detail(d);
        if party(b, w, stucco, h) {
            continue;
        }
        let mut r = l.rng(STRIP + i as u64);
        let f = &w.f;
        let lift = w.ground.min(1.2);
        let street = (i == l.front || w.faces_street()) && w.len > 9.0;
        if !street {
            let mut o = Vec::new();
            let mut u = 3.0;
            while u < w.len - 2.0 {
                let color = rgb(0x8c8474);
                o.push(Opening::new(
                    u,
                    1.0,
                    lift,
                    2.15,
                    Fill::Door {
                        color,
                        light: false,
                    },
                ));
                u += 7.5;
            }
            let wall = stucco.clad(clad, w.ground);
            facades::punched(b, p, f, wall, [0.0, w.len, 0.0, h], &o, d);
            continue;
        }
        let head = (lift + 4.4).min(h);
        shops(c, b, l, w, stucco, base, [lift, head], trade, &mut r, d);
        b.rect(stucco, f, 0.0, w.len, head, h, 0.0);
        // The walk's roof, on posts, unless the street is too close.
        let deep = 2.6;
        if w.street.is_none_or(|s| s.curb() > 5.0) && d != Detail::Far {
            let v = lift + 3.05;
            b.bar(
                stucco,
                f,
                0.0,
                w.len,
                v + 1.45,
                v + 1.75,
                0.0,
                deep,
                skip::BACK,
            );
            let n = (w.len / 7.5).round().max(1.0) as u32;
            for k in 0..=n {
                let u = (w.len * k as f32 / n as f32).within(0.3, w.len - 0.3);
                b.bar(
                    base,
                    f,
                    u - 0.28,
                    u + 0.28,
                    0.0,
                    lift + 1.0,
                    deep - 0.56,
                    deep,
                    skip::BOTTOM,
                );
                b.bar(
                    stucco,
                    f,
                    u - 0.2,
                    u + 0.2,
                    lift + 1.0,
                    v + 1.45,
                    deep - 0.48,
                    deep - 0.08,
                    skip::CAPS,
                );
            }
            if d == Detail::Near {
                let s = facades::shelf_down(f, 0.0, v + 1.44);
                for k in 0..n {
                    let u = w.len * (k as f32 + 0.5) / n as f32;
                    b.rect(p.lamp(Lamp::Ceiling), &s, u - 0.15, u + 0.15, 1.2, 1.5, 0.0);
                }
            }
        }
        // Raised parapets at the ends and the middle.
        if d != Detail::Far && w.len > 24.0 {
            for t in [0.1, 0.5, 0.9] {
                let u = (w.len * t).within(3.2, w.len - 3.2);
                b.bar(stucco, f, u - 3.0, u + 3.0, h - 0.8, h + 1.5, -0.8, 0.25, 0);
                let cap = stucco.shaded(1.12);
                b.bar(cap, f, u - 3.15, u + 3.15, h + 1.5, h + 1.75, -0.95, 0.4, 0);
            }
        }
    }
    top(c, b, l, stucco, coping(&mut built), 0.8, d);
}

/// Two floors of rooms on open walkways, and a sign on the street.
pub fn motel(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let p = c.palette;
    let wall = match rng.below(3) {
        0 => brick(&mut rng, 0.5),
        _ => Skin::new(
            Surface::Stucco.into(),
            rng.pick(&[
                WHITE,
                rgb(0xf4d8a8),
                rgb(0xa8ccc8),
                rgb(0xf0b898),
                rgb(0xffe8d0),
            ]),
        ),
    };
    let wall = l.walled(wall);
    let accent = rng.pick(&[rgb(0x2c7a78), rgb(0xb03a2a), rgb(0x2c4a7c), rgb(0xc87a24)]);
    let trim = Skin::new(p.paint, rgb(0xe8e4d8));
    let floors = (l.height / 2.9).round().clamp(1.0, 3.0) as u32;
    let story = l.height / floors as f32;
    for (i, w) in l.walls.iter().enumerate() {
        let d = w.detail(d);
        if party(b, w, wall, l.height) {
            continue;
        }
        let long = w.len > 9.0;
        let n = (w.len / 3.9) as u32;
        let mut o = Vec::new();
        for fl in 0..floors {
            let v = story * fl as f32 + if fl == 0 { w.ground.min(1.0) } else { 0.0 };
            for k in 0..if long { n } else { 0 } {
                let u = w.len * (k as f32 + 0.5) / n as f32;
                let door = Fill::Door {
                    color: accent,
                    light: false,
                };
                o.push(Opening::new(u - 1.1, 0.95, v + 0.03, 2.05, door));
                let win = Window::new(Glass::Home, rgb(0xb8bab8), 2, 1);
                o.push(Opening::new(
                    u + 0.55,
                    1.6,
                    v + 0.85,
                    1.2,
                    Fill::Window(win),
                ));
            }
        }
        facades::punched(b, p, &w.f, wall, [0.0, w.len, 0.0, l.height], &o, d);
        if d == Detail::Far || !long || w.street.is_some_and(|s| s.curb() < 4.0) {
            continue;
        }
        let deep = 1.5;
        let slab = Skin::from(Surface::ConcretePanel);
        for fl in 1..=floors {
            let v = story * fl as f32;
            b.bar(slab, &w.f, 0.0, w.len, v - 0.2, v, 0.0, deep, skip::BACK);
            if fl < floors {
                let iron = Skin::new(p.paint, accent);
                if d == Detail::Near {
                    super::commercial::rails(p, b, &w.f, iron, [0.0, w.len], v, deep);
                } else {
                    b.rect(iron, &w.f, 0.0, w.len, v + 0.95, v + 1.05, deep);
                }
            }
        }
        for k in 0..=n / 2 {
            let u = (w.len * k as f32 / (n / 2).max(1) as f32).within(0.1, w.len - 0.1);
            let (a, z) = (
                w.f.at(u, 0.0, deep - 0.1),
                w.f.at(u, l.height - 0.1, deep - 0.1),
            );
            b.tube(trim, a, z, 0.05, 0.05, 6, false);
        }
        if d == Detail::Near {
            for k in 0..n {
                let u = w.len * (k as f32 + 0.5) / n as f32;
                for fl in 0..floors {
                    let v = story * (fl + 1) as f32 - 0.21;
                    let s = facades::shelf_down(&w.f, u - 1.1, v);
                    b.rect(p.lamp(Lamp::Warm), &s, -0.09, 0.09, 0.4, 0.58, 0.0);
                }
            }
        }
        let _ = i;
    }
    top(c, b, l, wall, trim, 0.25, d);
    pole_sign(c, b, l, &names::motel(&mut rng), accent, d);
}

/// Sign on posts between the building and the street, like those along
/// Colfax Avenue.
pub fn pole_sign(c: &Ctx, b: &mut Builder, l: &Lot, name: &str, hue: Color, d: Detail) {
    let w = l.front();
    let Some(hit) = w.street else {
        return;
    };
    if d == Detail::Far || hit.curb() < 4.2 {
        return;
    }
    let p = c.palette;
    let out = hit.curb() - 3.6;
    let o = w.f.at(w.len * 0.15 + 1.0, 0.0, out);
    if contains(&l.outer, o.truncate()) {
        return;
    }
    // The sign's faces look up and down the street.
    let f = Frame {
        o,
        r: w.f.n,
        up: w.f.up,
        n: -w.f.r,
    };
    let steel = Skin::new(p.paint, rgb(0x6c6e70));
    let g = w.ground;
    for u in [-1.1, 1.1] {
        b.tube(
            steel,
            f.at(u, g - 0.3, 0.0),
            f.at(u, 7.6, 0.0),
            0.09,
            0.09,
            8,
            false,
        );
    }
    let case = Skin::new(p.paint, hue);
    let (first, last) = name.rsplit_once(' ').unwrap_or((name, ""));
    b.bar(case, &f, -1.7, 1.7, 5.7, 7.9, -0.2, 0.2, 0);
    b.bar(steel, &f, -1.4, 1.4, 4.3, 5.4, -0.14, 0.14, 0);
    // An arrow of bulbs toward the driveway.
    for s in [f, f.flipped()] {
        let text = |size, color| Text::new(Font::Script, size, color).ink(Ink::Lit);
        p.write_within(
            b,
            &s,
            text(0.62, rgb(0xfff0c8)),
            [0.0, 6.95, 0.2],
            3.1,
            first,
        );
        let t = Text::new(Font::Poster, 0.72, rgb(0xff5a3c)).ink(Ink::Lit);
        p.write_within(b, &s, t, [0.0, 5.95, 0.2], 3.0, &last.to_uppercase());
        b.rect(p.lamp(Lamp::PanelWhite), &s, -1.3, 1.3, 4.4, 5.3, 0.145);
        let t = Text::new(Font::Poster, 0.3, rgb(0x2a2a2c)).align(Align::Center);
        p.write(b, &s, t, [0.0, 4.92, 0.145], "WEEKLY RATES");
        p.write(b, &s, t, [0.0, 4.5, 0.145], "FREE HBO");
        if d == Detail::Near {
            for k in 0..14 {
                let u = -1.6 + 3.2 * k as f32 / 13.0;
                for v in [5.78, 7.82] {
                    b.sphere(p.lamp(Lamp::Warm), s.at(u, v, 0.23), 0.045, 5);
                }
            }
        }
    }
}

/// Gabled churches with pointed windows and a steeple.
pub fn church(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let p = c.palette;
    let wall = match rng.below(4) {
        0 => Skin::new(Surface::Stone.into(), rng.pick(&[WHITE, rgb(0xf4dcc8)])),
        1 => Skin::new(Surface::SidingPainted.into(), WHITE),
        _ => brick(&mut rng, 0.6),
    };
    let wall = l.walled(wall);
    let trim = Skin::new(Surface::ConcretePanel.into(), LIMESTONE);
    let cover = roofs::cover(&l.outer).filter(|_| l.roof() != Roof::Flat);
    let half = cover.as_ref().map_or(0.0, |r| r[0].half.min_element());
    let pitch = 0.95f32.min(l.height * 0.55 / half.max(0.1));
    let eave = l.height - half * pitch;
    for (i, w) in l.walls.iter().enumerate() {
        let d = w.detail(d);
        if party(b, w, wall, eave) {
            continue;
        }
        let lift = w.ground.min(1.5);
        let mut o = Vec::new();
        let n = (w.len / 3.8) as u32;
        let tall = (eave * 0.55).clamp(1.6, 5.0);
        for k in 0..n {
            let u = w.len * (k as f32 + 0.5) / n as f32;
            if i == l.front && k == n / 2 {
                let door = Fill::Door {
                    color: rgb(0x5a2a1c),
                    light: false,
                };
                o.push(Opening::new(u, 1.8, lift + 0.3, 2.7, door));
            } else {
                let win = Window {
                    recess: 0.25,
                    ..Window::new(Glass::Dark, rgb(0x3a3230), 2, 4)
                };
                let v = (eave * 0.22).max(lift + 0.6);
                o.push(Opening::new(
                    u,
                    1.1,
                    v,
                    tall,
                    Fill::Window(win.trimmed(trim)),
                ));
            }
        }
        facades::punched(b, p, &w.f, wall, [0.0, w.len, 0.0, eave], &o, d);
    }
    let Some(rects) = cover else {
        top(c, b, l, wall, trim, 0.6, d);
        return;
    };
    let s = Pitched {
        roof: l.roofed(
            c.palette.shingle,
            Skin::from(Surface::RoofShingle).shaded(0.8),
        ),
        gable: wall,
        trim,
        pitch,
        overhang: 0.35,
        hip: false,
        gutter: Some(trim),
        braces: false,
        street: l.street_sides(),
        seen: l.seen_sides(),
    };
    for r in &rects {
        roofs::pitched(b, &r.along(), l.base + eave, &s, d);
    }
    // Steeple at the corner nearest the street.
    let w = l.front();
    let r = (half * 0.32).clamp(1.2, 2.6);
    let f = Frame {
        o: w.f.at(r + 0.1, 0.0, -r + 0.25),
        ..w.f
    };
    let h = l.height * 1.15;
    b.bar(wall, &f, -r, r, 0.0, h, -r, r, skip::CAPS);
    b.bar(
        trim,
        &f,
        -r - 0.15,
        r + 0.15,
        h,
        h + 0.35,
        -r - 0.15,
        r + 0.15,
        0,
    );
    if d == Detail::Near {
        for k in 0..4 {
            let g = f
                .turned(k as f32 * std::f32::consts::FRAC_PI_2)
                .moved(0.0, 0.0, r);
            b.rect(p.void, &g, -r * 0.45, r * 0.45, h - 2.6, h - 0.6, 0.02);
        }
    }
    let tip = f.at(0.0, h + 0.35 + r * 3.2, 0.0);
    let base: [Vec2; 4] = [(-r, r), (r, r), (r, -r), (-r, -r)].map(Vec2::from);
    for k in 0..4 {
        let (q, z) = (base[k], base[(k + 1) % 4]);
        b.tri(
            s.roof,
            [f.at(q.x, h + 0.35, q.y), f.at(z.x, h + 0.35, z.y), tip],
        );
    }
    let cross = Skin::from(p.gold);
    let g = Frame { o: tip, ..f };
    b.bar(cross, &g, -0.05, 0.05, -0.2, 1.4, -0.05, 0.05, 0);
    b.bar(cross, &g, -0.4, 0.4, 0.8, 0.9, -0.05, 0.05, 0);
    let _ = bounding_box;
}
