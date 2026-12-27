//! Houses and garages by era.

use glam::{Vec2, Vec3};
use rtd_core::world::Roof;
use rtd_render::Surface;

use super::Ctx;
use super::commercial::{self, brick, party};
use super::district::District;
use super::lot::{Lot, Wall, plan};
use crate::facades::{self, Detail, Fill, Opening, Window, skip_flat};
use crate::kit::{Builder, Color, Frame, Rng, Skin, WHITE, Within, rgb, skip};
use crate::palette::{Glass, Lamp};
use crate::roofs::{self, Pitched, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Era {
    /// Tall, narrow brick with a steep front gable, 1880 to 1900.
    Victorian,
    /// Two-story box with a hipped roof, a dormer, and a wide porch.
    Square,
    Bungalow,
    Tudor,
    Ranch,
    /// Subdivision house with an attached garage.
    Suburban,
    /// Boxy infill with flat roofs.
    Modern,
    Mountain,
}

fn era(l: &Lot, rng: &mut Rng) -> Era {
    let two = l.height > 7.2;
    let r = rng.unit();
    match l.district {
        District::Foothills => Era::Mountain,
        District::Suburb => {
            if r < 0.04 {
                Era::Modern
            } else {
                Era::Suburban
            }
        }
        District::Midcentury => {
            if two {
                Era::Suburban
            } else {
                Era::Ranch
            }
        }
        _ if l.roof() == Roof::Flat => Era::Modern,
        _ if two && l.area < 130.0 => {
            if r < 0.6 {
                Era::Victorian
            } else {
                Era::Square
            }
        }
        _ if two => {
            if r < 0.6 {
                Era::Square
            } else if r < 0.8 {
                Era::Victorian
            } else {
                Era::Tudor
            }
        }
        _ if r < 0.72 => Era::Bungalow,
        _ if r < 0.88 => Era::Tudor,
        _ => Era::Ranch,
    }
}

const SIDING: &[Color] = &[
    WHITE,
    rgb(0xe8dcc0),
    rgb(0xc8d0c4),
    rgb(0xb0bcc4),
    rgb(0xd8c4a4),
    rgb(0x9cacac),
    rgb(0xbfb29c),
    rgb(0x8a9098),
    rgb(0xe8e0d0),
    rgb(0xa8b49c),
];
const DOORS: &[Color] = &[
    rgb(0x7a2e26),
    rgb(0x2c4a5a),
    rgb(0x3a4a34),
    rgb(0x5a3c26),
    rgb(0xe8e4d8),
    rgb(0x2a2b2d),
    rgb(0xc07a2c),
    rgb(0x486a70),
];

struct Style {
    lower: Skin,
    upper: Skin,
    trim: Skin,
    roof: Skin,
    pitch: f32,
    overhang: f32,
    hip: bool,
    window: Window,
    /// Window width and height.
    size: Vec2,
    spacing: f32,
    /// First floor above the ground.
    plinth: f32,
}

fn style(c: &Ctx, l: &Lot, era: Era, rng: &mut Rng) -> Style {
    let p = c.palette;
    let paint = |c: Color| Skin::new(p.paint, c);
    let siding = Skin::new(Surface::SidingPainted.into(), rng.pick(SIDING));
    let stucco = Skin::new(
        Surface::Stucco.into(),
        rng.pick(&[WHITE, rgb(0xfff0d8), rgb(0xe0d4c0), rgb(0xf0c8a0)]),
    );
    let bricks = brick(rng, 0.65);
    let white = rng.pick(&[rgb(0xece8de), rgb(0xece8de), rgb(0xd8cfb8), rgb(0x3c3f3c)]);
    let shingle = Skin::new(
        Surface::RoofShingle.into(),
        rng.pick(&[
            WHITE,
            rgb(0xe8dccc),
            rgb(0xc8ccd4),
            rgb(0xd0b8a4),
            rgb(0xb4b0ac),
            rgb(0xb8c0b0),
        ]),
    );
    let win = |across, down| Window::new(Glass::Home, white, across, down).trimmed(paint(white));
    let (lower, upper) = match era {
        Era::Victorian | Era::Square | Era::Bungalow => {
            if rng.chance(0.78) {
                (bricks, bricks)
            } else {
                (siding, siding)
            }
        }
        Era::Tudor => (bricks, if rng.chance(0.5) { stucco } else { bricks }),
        Era::Ranch => {
            if rng.chance(0.62) {
                (bricks, bricks)
            } else {
                (siding, siding)
            }
        }
        Era::Suburban => {
            if rng.chance(0.45) {
                (bricks, siding)
            } else {
                (siding, siding)
            }
        }
        Era::Modern => (
            rng.pick(&[
                stucco,
                bricks,
                Skin::new(Surface::MetalPanel.into(), rgb(0x5c6064)),
            ]),
            rng.pick(&[
                stucco,
                Skin::new(Surface::SidingWood.into(), rgb(0xffe8cc)),
                Skin::new(Surface::MetalPanel.into(), rgb(0x44484c)),
            ]),
        ),
        Era::Mountain => {
            let wood = Skin::new(
                Surface::SidingWood.into(),
                rng.pick(&[WHITE, rgb(0xd8b898)]),
            );
            (
                if rng.chance(0.4) {
                    Surface::Stone.into()
                } else {
                    wood
                },
                wood,
            )
        }
    };
    let (lower, upper) = (l.walled(lower), l.walled(upper));
    let (pitch, overhang, hip, window, size, spacing, plinth) = match era {
        Era::Victorian => (1.0, 0.35, false, win(1, 2), Vec2::new(0.85, 1.75), 2.8, 0.7),
        Era::Square => (0.55, 0.7, true, win(1, 2), Vec2::new(1.0, 1.55), 3.4, 0.8),
        Era::Bungalow => (0.42, 0.75, false, win(2, 2), Vec2::new(1.3, 1.35), 3.4, 0.6),
        Era::Tudor => (0.95, 0.2, false, win(3, 3), Vec2::new(1.2, 1.35), 3.4, 0.4),
        Era::Ranch => (
            0.32,
            0.6,
            rng.chance(0.45),
            win(2, 1),
            Vec2::new(1.6, 1.15),
            3.8,
            0.3,
        ),
        Era::Suburban => (
            0.58,
            0.4,
            l.roof() == Roof::Hipped && rng.chance(0.5),
            win(2, 2),
            Vec2::new(1.25, 1.4),
            3.6,
            0.3,
        ),
        Era::Modern => (
            0.0,
            0.0,
            false,
            Window::new(Glass::Home, rgb(0x232426), 2, 1),
            Vec2::new(1.9, 1.7),
            3.6,
            0.3,
        ),
        Era::Mountain => (0.6, 0.8, false, win(2, 1), Vec2::new(1.5, 1.5), 3.6, 0.5),
    };
    Style {
        lower,
        upper,
        trim: paint(white),
        roof: if era == Era::Mountain && rng.chance(0.4) {
            Skin::new(Surface::MetalCorrugated.into(), rgb(0x6a7a6c))
        } else {
            l.roofed(c.palette.shingle, shingle)
        },
        pitch,
        overhang,
        hip,
        window,
        size,
        spacing,
        plinth,
    }
}

pub fn house(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    let mut rng = l.rng(1);
    let era = era(l, &mut rng);
    let s = style(c, l, era, &mut rng);
    let cover = if era == Era::Modern {
        None
    } else {
        roofs::cover(&l.outer)
    };
    let half = cover.as_ref().map_or(0.0, |r| {
        r.iter().map(|r| r.half.min_element()).fold(0.0, f32::max)
    });
    let floors = if l.height > 9.8 {
        3
    } else if l.height > 6.3 {
        2
    } else {
        1
    };
    let least = 2.5 * floors as f32 + 0.2;
    let pitch = s.pitch.min((l.height - least).max(1.0) / half.max(0.1));
    let eave = if cover.is_some() {
        (l.height - half * pitch).max(least)
    } else {
        l.height
    };
    let story = (eave - s.plinth) / floors as f32;
    // The eaves hide the wall above.
    let soffit = if cover.is_some() {
        eave - s.overhang * pitch - roofs::FASCIA
    } else {
        eave
    };
    let front = l.front();
    let ground = front.ground;

    let mut porch = Porch::plan(c, l, era, &mut rng);
    if front.len < 3.0 {
        porch.door = front.len / 2.0;
    }
    for (i, w) in l.walls.iter().enumerate() {
        let d = w.detail(d);
        if party(b, w, s.lower, eave) {
            continue;
        }
        let mut r = l.rng(200 + i as u64);
        wall(
            c,
            b,
            w,
            &s,
            era,
            [eave, story, soffit],
            floors,
            (i == l.front).then_some(&porch),
            &mut r,
            d,
        );
    }
    let z = l.base + eave;
    match &cover {
        Some(rects) => {
            for (i, r) in rects.iter().enumerate() {
                let gable = if matches!(era, Era::Square | Era::Ranch | Era::Suburban) {
                    Skin::new(Surface::SidingPainted.into(), s.trim.color)
                } else {
                    s.upper
                };
                // Bungalows and Victorians turn a gable to the street.
                let mut rect = r.along();
                let toward = rect.axis.dot(front.f.n.truncate()).abs();
                let aspect = rect.half.x / rect.half.y;
                let turn = match era {
                    Era::Bungalow | Era::Victorian | Era::Tudor => toward < 0.5 && aspect < 1.35,
                    Era::Suburban => i == 0 && toward > 0.5 && aspect < 1.5,
                    _ => false,
                };
                if turn {
                    rect = rect.turned();
                }
                let p = pitch.min((l.height - eave) * 1.02 / rect.half.y.max(0.1));
                let pitched = Pitched {
                    roof: s.roof,
                    gable,
                    trim: s.trim,
                    pitch: p.max(0.12),
                    overhang: s.overhang,
                    hip: s.hip,
                    gutter: (era != Era::Mountain).then_some(s.trim),
                    braces: era == Era::Bungalow,
                    street: l.street_sides(),
                    seen: l.seen_sides(),
                };
                roofs::pitched(b, &rect, z, &pitched, d);
                if d == Detail::Near {
                    roofs::spouts(b, &[rect], &l.outer, z, l.base + ground, &pitched);
                }
                if i == 0 && d != Detail::Far {
                    attic(c, b, l, &rect, &pitched, z, era, d);
                    if rng.chance(0.75) {
                        let q = rect.at(rect.half.x * 0.45, rect.half.y * 0.3);
                        chimney(
                            b,
                            q,
                            l.base + 0.5 * eave,
                            z + rect.half.y * p + 0.9,
                            s.lower,
                        );
                    }
                }
            }
        }
        None => commercial::top(c, b, l, s.upper, s.trim, 0.5, d),
    }
    porch.draw(c, b, l, &s, ground, d);
}

#[allow(clippy::too_many_arguments)]
fn wall(
    c: &Ctx,
    b: &mut Builder,
    w: &Wall,
    s: &Style,
    era: Era,
    [eave, story, soffit]: [f32; 3],
    floors: u32,
    porch: Option<&Porch>,
    rng: &mut Rng,
    d: Detail,
) {
    let p = c.palette;
    let f = &w.f;
    let split = s.plinth + story;
    if d == Detail::Far {
        let v = if s.lower == s.upper || floors < 2 {
            eave
        } else {
            split
        };
        b.rect(s.lower, f, 0.0, w.len, 0.0, v, 0.0);
        b.rect(s.upper, f, 0.0, w.len, v, eave, 0.0);
        return;
    }
    let mut o: Vec<Opening> = Vec::new();
    let lift = w.ground.min(1.2);
    if let Some(porch) = porch {
        let color = porch.color;
        let v = lift + porch.rise;
        o.push(Opening::new(
            porch.door,
            0.95,
            v,
            2.1,
            Fill::Door { color, light: true },
        ));
        if let Some((u, width)) = porch.garage {
            o.push(Opening::new(
                u,
                width,
                lift,
                2.15,
                Fill::Garage(porch.garage_color),
            ));
        }
    }
    let n = ((w.len - 0.6) / s.spacing).round() as i32;
    for fl in 0..floors {
        let v = s.plinth.max(lift) + story * fl as f32;
        for i in 0..n {
            let u = 0.3 + (w.len - 0.6) * (i as f32 + 0.5) / n as f32;
            if porch.is_none() && rng.chance(0.22) {
                continue;
            }
            // Picture windows beside the front door.
            let big = porch.is_some() && fl == 0 && era != Era::Victorian;
            let k = if big {
                1.35
            } else {
                rng.pick(&[1.0, 1.0, 0.8])
            };
            let width = (s.size.x * k).min(w.len / n as f32 - 0.5);
            let height = s.size.y.min(story - 1.0);
            if width > 0.5 {
                let head = (soffit - 0.3 - v).clamp(2.0, 2.25);
                let sill = (head - height).max(0.35);
                o.push(Opening::new(
                    u,
                    width,
                    v + sill,
                    height,
                    Fill::Window(s.window),
                ));
            }
        }
    }
    if s.lower == s.upper || floors < 2 {
        facades::punched(b, p, f, s.lower, [0.0, w.len, 0.0, eave], &o, d);
    } else {
        let (low, high): (Vec<Opening>, Vec<Opening>) = o.iter().partition(|o| o.v0 < split - 0.3);
        facades::punched(b, p, f, s.lower, [0.0, w.len, 0.0, split], &low, d);
        facades::punched(b, p, f, s.upper, [0.0, w.len, split, eave], &high, d);
        b.bar(
            s.trim,
            f,
            0.0,
            w.len,
            split - 0.1,
            split + 0.1,
            0.0,
            0.03,
            skip::BACK,
        );
    }
    if d == Detail::Near {
        let foot = Skin::from(Surface::ConcreteWall);
        let top = (s.plinth + lift - 0.25).max(0.15);
        let door = porch.map_or(f32::MIN, |p| p.garage.map_or(f32::MIN, |g| g.0 - g.1 / 2.0));
        if door == f32::MIN {
            b.rect(foot, f, 0.0, w.len, 0.0, top, 0.012);
            // Water table, which sheds rain off the foundation.
            let ledge = [(0.0, 0.0), (0.035, 0.0), (0.035, 0.03), (0.0, 0.055)];
            let skin = if s.lower.mat == Surface::SidingPainted.into() {
                s.trim
            } else {
                Surface::ConcretePanel.into()
            };
            // The ledges of two walls close each other's ends.
            let (ends, ledge) = ([-0.035, w.len + 0.035], ledge.map(Vec2::from));
            b.sweep(skin, &f.moved(0.0, top, 0.0), ends, &ledge, false);
        }
        if era != Era::Modern {
            // Frieze board under the eave, and boards at the corners.
            let hidden = skip::BACK | skip::TOP | skip::ENDS;
            b.bar(
                s.trim,
                f,
                -0.025,
                w.len + 0.025,
                soffit - 0.16,
                soffit,
                0.0,
                0.025,
                hidden,
            );
            let sided = |s: Skin| s.mat == Surface::SidingPainted.into();
            let from = if sided(s.lower) { top + 0.06 } else { split };
            let to = if sided(s.upper) {
                soffit
            } else {
                split.min(soffit)
            };
            // The boards of the next walls cover the outer sides.
            let hidden = skip::BACK | skip::CAPS;
            let ends = [
                (-0.022, 0.09, hidden | skip::LEFT),
                (w.len - 0.09, w.len + 0.022, hidden | skip::RIGHT),
            ];
            for (a, z, hidden) in ends.into_iter().filter(|_| to - from > 0.5) {
                b.bar(s.trim, f, a, z, from, to, 0.0, 0.022, hidden);
            }
        }
    }
}

/// Front steps, porch, and garage door.
struct Porch {
    /// Along the front wall, to the middle of the door.
    door: f32,
    color: Color,
    /// Door sill above the ground.
    rise: f32,
    width: f32,
    depth: f32,
    /// Middle and width of the garage door.
    garage: Option<(f32, f32)>,
    garage_color: Color,
    covered: bool,
}

impl Porch {
    fn plan(c: &Ctx, l: &Lot, era: Era, rng: &mut Rng) -> Self {
        let w = l.front();
        let len = w.len;
        let garage = (era == Era::Suburban && len > 9.0 && l.area > 110.0
            || era == Era::Ranch && len > 14.0 && rng.chance(0.55))
        .then(|| {
            let width = if len > 11.0 { 4.9 } else { 2.7 };
            let sides = [0.0, 1.0].map(|k| width / 2.0 + 0.5 + k * (len - width - 1.0));
            let pick = sides[usize::from(!rng.chance(0.5))];
            let drive = sides.map(|u| c.driveway(w.f.at(u, 0.0, 2.0).truncate()));
            let u = match drive {
                [true, false] => sides[0],
                [false, true] => sides[1],
                _ => pick,
            };
            (u, width)
        });
        let door = match garage {
            Some((u, w)) if u < len / 2.0 => u + w / 2.0 + 1.6,
            Some((u, w)) => u - w / 2.0 - 1.6,
            None => match era {
                Era::Square | Era::Bungalow => len * rng.pick(&[0.28, 0.5, 0.72]),
                _ => len * rng.range(0.3, 0.7),
            },
        };
        let (width, depth, rise, covered) = match era {
            Era::Square => ((len - 0.6).min(9.0), 2.3, 0.8, true),
            Era::Bungalow => ((len * 0.8).min(8.0), 2.2, 0.6, true),
            Era::Victorian => ((len * 0.55).min(4.0), 1.7, 0.7, true),
            Era::Tudor => (2.0, 1.2, 0.4, false),
            Era::Suburban => (2.6, 1.6, 0.25, true),
            Era::Mountain => ((len * 0.7).min(8.0), 2.4, 0.5, true),
            _ => (1.8, 1.2, 0.3, false),
        };
        Self {
            door,
            color: rng.pick(DOORS),
            rise,
            width,
            depth,
            garage,
            garage_color: rng.pick(&[rgb(0xe8e4da), rgb(0xe8e4da), rgb(0xc4b8a0), rgb(0x6a5a48)]),
            covered,
        }
    }

    fn draw(&self, c: &Ctx, b: &mut Builder, l: &Lot, s: &Style, ground: f32, d: Detail) {
        if d == Detail::Far {
            return;
        }
        let w = l.front();
        let p = c.palette;
        let lift = ground.min(1.2);
        let v = lift + self.rise;
        // Room between the wall and the sidewalk.
        let limit = w.street.map_or(6.0, |h| h.curb() - 2.6);
        let depth = self.depth.min(limit);
        if depth < 0.6 || w.party > 1.0 {
            return;
        }
        let half = self.width / 2.0;
        let mid = if self.width > w.len * 0.7 {
            w.len / 2.0
        } else {
            self.door
                .within(half.min(w.len / 2.0), (w.len - half).max(w.len / 2.0))
        };
        let (u0, u1) = (mid - half, mid + half);
        let f = &w.f;
        let floor = Skin::from(Surface::Sidewalk);
        b.bar(
            floor,
            f,
            u0,
            u1,
            0.0,
            v,
            0.0,
            depth,
            skip::BACK | skip::BOTTOM,
        );
        let near = d == Detail::Near;
        let steps = if near {
            (self.rise / 0.18).ceil() as u32
        } else {
            0
        };
        for i in 1..steps {
            let top = v - self.rise * i as f32 / steps as f32;
            let out = depth + 0.3 * i as f32;
            let r = [self.door - 0.75, self.door + 0.75];
            b.bar(
                floor,
                f,
                r[0],
                r[1],
                0.0,
                top,
                out - 0.3,
                out,
                skip::BACK | skip::BOTTOM,
            );
        }
        if self.covered {
            let top = v + 2.45;
            let brick = s.lower;
            let n = if self.width > 6.0 { 3 } else { 2 };
            for i in 0..n {
                let u = u0 + 0.25 + (self.width - 0.5) * i as f32 / (n - 1) as f32;
                let post = |b: &mut Builder, s: Skin, r: f32, a: f32, z: f32| {
                    let m = depth - 0.28;
                    let omit = skip::CAPS | if near { 0 } else { skip::BACK };
                    b.bar(s, f, u - r, u + r, a, z, m - r, m + r, omit);
                };
                if self.width > 5.0 && near {
                    post(b, brick, 0.24, v, v + 0.95);
                    let m = depth - 0.28;
                    let cap = Skin::from(Surface::ConcretePanel);
                    b.bar(
                        cap,
                        f,
                        u - 0.28,
                        u + 0.28,
                        v + 0.95,
                        v + 1.02,
                        m - 0.28,
                        m + 0.28,
                        0,
                    );
                    post(b, s.trim, 0.12, v + 1.02, top);
                } else {
                    post(b, s.trim, 0.075, v, top);
                }
            }
            b.bar(
                s.trim,
                f,
                u0,
                u1,
                top,
                top + 0.22,
                depth - 0.42,
                depth - 0.14,
                0,
            );
            // Shed roof back to the wall.
            let (lo, hi) = (top + 0.22, top + 0.22 + depth * 0.32);
            let (a, z, out) = (u0 - 0.3, u1 + 0.3, depth + 0.2);
            b.quad(
                s.roof,
                [
                    f.at(a, lo, out),
                    f.at(z, lo, out),
                    f.at(z, hi, 0.0),
                    f.at(a, hi, 0.0),
                ],
            );
            b.shaded(110, |b| {
                b.quad(
                    s.trim.shaded(0.8),
                    [
                        f.at(z, lo - 0.05, out),
                        f.at(a, lo - 0.05, out),
                        f.at(a, lo, 0.0),
                        f.at(z, lo, 0.0),
                    ],
                );
            });
            b.rect(s.trim, f, a, z, lo - 0.12, lo, out);
            b.tri(
                s.trim,
                [f.at(a, lo, 0.0), f.at(a, lo, out), f.at(a, hi, 0.0)],
            );
            b.tri(
                s.trim,
                [f.at(z, lo, out), f.at(z, lo, 0.0), f.at(z, hi, 0.0)],
            );
        }
        let u = self.door + 0.75;
        let lit = l.rng(31).chance(0.34);
        if lit && d == c.finest {
            // Near enough to light the wall and the ceiling, too, but not the eaves
            // above the porch's roof.
            c.point(f.at(u, v + 1.8, 0.45), [1.0, 0.72, 0.42], 22.0, 2.8);
        }
        if lit || d == Detail::Near {
            let glass = if lit {
                Skin::from(p.lamp(Lamp::Warm))
            } else {
                p.painted(Lamp::Warm.off())
            };
            let (x, up) = ([u - 0.07, u + 0.07], [v + 1.74, v + 1.92]);
            b.bar(glass, f, x[0], x[1], up[0], up[1], 0.0, 0.14, skip::BACK);
        }
        if d == Detail::Near {
            for up in [[v + 1.7, v + 1.74], [v + 1.92, v + 1.98]] {
                let iron = p.painted(rgb(0x2a2a2a));
                let (x, out) = ([u - 0.09, u + 0.09], 0.16);
                b.bar(iron, f, x[0], x[1], up[0], up[1], 0.0, out, skip::BACK);
            }
            if let Some((u, width)) = self.garage {
                let _ = width;
                let lens = facades::shelf_down(f, u, lift + 2.4);
                b.rect(p.lamp(Lamp::Warm), &lens, -0.08, 0.08, 0.05, 0.15, 0.0);
            }
        }
    }
}

/// Windows in gables, and a dormer on hipped roofs.
#[allow(clippy::too_many_arguments)]
fn attic(c: &Ctx, b: &mut Builder, l: &Lot, r: &Rect, s: &Pitched, eave: f32, era: Era, d: Detail) {
    let n = l.front().f.n.truncate();
    let rise = r.half.y * s.pitch;
    let win = Window::new(Glass::Home, s.trim.color, 2, 1).trimmed(s.trim);
    if !s.hip {
        if rise < 1.6 {
            return;
        }
        for side in [-1.0f32, 1.0] {
            let axis = r.axis * side;
            let o = r.at(r.half.x * side, 0.0).extend(eave);
            let f = Frame {
                o,
                r: Vec3::Z.cross(axis.extend(0.0)),
                up: Vec3::Z,
                n: axis.extend(0.0),
            };
            let h = (rise * 0.45).min(1.3);
            facades::window(b, c.palette, &f, [-0.5, 0.5, 0.35, 0.35 + h], 0.03, &win, d);
        }
        return;
    }
    if era != Era::Square || rise < 1.5 {
        return;
    }
    // Hipped dormer facing the street.
    let across = r.axis.dot(n).abs() < 0.7;
    let (half, dir) = if across {
        (r.half.y, r.axis.perp() * r.axis.perp().dot(n).signum())
    } else {
        (r.half.x, r.axis * r.axis.dot(n).signum())
    };
    let base = eave + 0.45 * s.pitch;
    let face = r.center + dir * (half - 0.45);
    let deep = 1.4 / s.pitch;
    let f = Frame {
        o: face.extend(base),
        r: Vec3::Z.cross(dir.extend(0.0)),
        up: Vec3::Z,
        n: dir.extend(0.0),
    };
    let (w, h) = (1.15, 1.15);
    b.bar(
        s.gable,
        &f,
        -w,
        w,
        0.0,
        h,
        -deep,
        0.0,
        skip::CAPS | skip::BACK,
    );
    facades::window(b, c.palette, &f, [-0.8, 0.8, 0.2, 1.0], 0.02, &win, d);
    let rect = Rect {
        center: face - dir * (deep * 0.5 - 0.1),
        axis: dir,
        half: Vec2::new(deep * 0.5, w),
    };
    roofs::pitched(
        b,
        &rect,
        base + h,
        &Pitched {
            pitch: 0.5,
            overhang: 0.3,
            hip: true,
            gutter: None,
            ..*s
        },
        d,
    );
}

fn chimney(b: &mut Builder, q: Vec2, z0: f32, z1: f32, s: Skin) {
    let f = Frame::facing(q.extend(0.0), 0.0);
    let skin = if s.mat == Surface::SidingPainted.into() {
        Surface::BrickRed.into()
    } else {
        s
    };
    b.bar(skin, &f, -0.4, 0.4, z0, z1, -0.28, 0.28, skip::CAPS);
    let cap = Skin::from(Surface::ConcretePanel);
    b.bar(cap, &f, -0.46, 0.46, z1, z1 + 0.1, -0.34, 0.34, 0);
}

/// Detached garages and sheds, most of them on alleys.
pub fn garage(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    outbuilding(c, b, l, d, false);
}

/// Public toilets and equipment rooms.
pub fn service(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
    outbuilding(c, b, l, d, true);
}

fn outbuilding(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail, service: bool) {
    let mut rng = l.rng(1);
    let wall = match rng.below(4) {
        0 | 1 if service => {
            let tint = rng.pick(&[WHITE, rgb(0xfff0dc), rgb(0xe8d2bc)]);
            Skin::new(Surface::ConcreteBlock.into(), tint)
        }
        _ if service => brick(&mut rng, 0.4),
        0 => brick(&mut rng, 0.7),
        1 => Skin::new(Surface::Stucco.into(), WHITE),
        _ => Skin::new(Surface::SidingPainted.into(), rng.pick(SIDING)),
    };
    let wall = l.walled(wall);
    let trim = Skin::new(c.palette.paint, rgb(0xe4e0d6));
    let cover = roofs::cover(&l.outer);
    let half = cover.as_ref().map_or(0.0, |r| r[0].half.min_element());
    let flat = l.roof() == Roof::Flat || cover.is_none();
    let rise = if flat {
        0.0
    } else {
        (half * 0.42).min(l.height * 0.4)
    };
    let eave = (l.height - rise).max(2.3);
    // The door faces the nearest alley or street.
    let door = (0..l.walls.len())
        .filter(|&i| l.walls[i].len > 2.8 && l.walls[i].party < 1.0)
        .map(|i| {
            let w = &l.walls[i];
            let q = plan(&w.f, w.len / 2.0, 1.0) + (l.world - l.center);
            (i, c.streets.clearance(q))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|d| d.0);
    for (i, w) in l.walls.iter().enumerate() {
        let d = w.detail(d);
        if party(b, w, wall, eave) {
            continue;
        }
        let mut o = Vec::new();
        let lift = w.ground.min(0.8);
        if service {
            let high = (eave - 0.75).min(2.1);
            let steel = Fill::Door {
                color: rgb(0x4a5550),
                light: false,
            };
            let louver = Fill::Window(Window::new(Glass::Office, rgb(0x5a6064), 1, 3));
            let sides: &[f32] = if w.len > 5.0 {
                &[0.25, 0.75]
            } else if w.len > 1.8 {
                &[0.5]
            } else {
                &[]
            };
            for u in sides.iter().map(|t| w.len * t) {
                o.push(if Some(i) == door {
                    Opening::new(u, 1.0, lift, 2.1, steel)
                } else {
                    Opening::new(u, 1.0, high, 0.45, louver)
                });
            }
            if Some(i) == door && d == Detail::Near {
                let up = (eave - 0.4).min(2.5);
                let gray = rgb(0x55585a);
                let lamp = facades::wall_lamp(b, c.palette, &w.f, w.len / 2.0, up, gray);
                let color = [1.0, 0.94, 0.84];
                c.point(lamp + w.f.n * 0.3, color, 45.0, 8.0);
                c.wash(lamp + w.f.n * 0.5, w.f.n, color, 45.0);
            }
        } else if Some(i) == door {
            let width = if w.len > 5.6 { 4.9 } else { 2.6 };
            let color = rng.pick(&[rgb(0xe8e4da), rgb(0xbdb6a6), rgb(0x8a8f90), rgb(0x6b5442)]);
            o.push(Opening::new(
                w.len / 2.0,
                width,
                lift,
                2.1,
                Fill::Garage(color),
            ));
        } else if w.len > 4.0 && rng.chance(0.4) {
            let win = Window::new(Glass::Home, trim.color, 2, 1);
            o.push(Opening::new(w.len / 2.0, 0.9, 1.3, 0.8, Fill::Window(win)));
        }
        facades::punched(b, c.palette, &w.f, wall, [0.0, w.len, 0.0, eave], &o, d);
    }
    let shingle = Skin::from(Surface::RoofShingle).shaded(rng.range(0.7, 1.0));
    let shingle = l.roofed(c.palette.shingle, shingle);
    match cover {
        Some(rects) if !flat => {
            let s = Pitched {
                roof: shingle,
                gable: wall,
                trim,
                pitch: rise / half.max(0.1),
                overhang: 0.3,
                hip: false,
                gutter: None,
                braces: false,
                street: l.street_sides(),
                seen: l.seen_sides(),
            };
            for r in rects {
                roofs::pitched(b, &r.along(), l.base + eave, &s, d);
            }
        }
        _ => {
            b.floor(
                l.roofed(c.palette.membrane, Skin::from(Surface::RoofMembrane)),
                &l.poly,
                l.base + l.height,
                true,
            );
            for w in &l.walls {
                b.rect(
                    wall,
                    &w.f,
                    0.0,
                    w.len,
                    eave.min(l.height),
                    l.height,
                    skip_flat(d),
                );
            }
        }
    }
}
