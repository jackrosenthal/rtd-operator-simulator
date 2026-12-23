//! Museums and theaters modeled from photos and aerial imagery.

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::civic::sign;
use super::forms::{arch, arched_panel, archivolt, pediment, stairs};
use super::halls::{sides, solid};
use super::massing::RoofShape;
use super::neon;
use super::stage::Stage;
use super::style::{Finish, Glow, Pattern};
use crate::facades::{self, Curtain};
use crate::kit::{Frame, Rng, inset, polygon, rgb, ring as points, skip};
use crate::palette::{Font, Glass};

/// Concrete cast against boards of uneven width, which leaves ragged fins.
fn board_marks(s: &mut Stage, f: &Frame, [u0, u1]: [f32; 2], [v0, v1]: [f32; 2], color: u32) {
    if s.far() {
        return;
    }
    let near = s.near();
    let skin = s.tint(Surface::ConcreteWall, color);
    let mut rng = Rng::at(f.o.x + v0, f.o.y);
    let mut u = u0 + 0.1;
    while u < u1 - 0.3 {
        let shade = skin.shaded(rng.range(0.86, 1.1));
        if near {
            let (w, d) = (rng.range(0.03, 0.09), rng.range(0.03, 0.1));
            let cut = v0 + (v1 - v0) * rng.range(0.0, 0.5);
            let foot = if rng.chance(0.3) { cut } else { v0 };
            s.b.bar(
                shade,
                f,
                u,
                u + w,
                foot,
                v1,
                0.0,
                d,
                skip::BACK | skip::CAPS,
            );
            u += rng.range(0.22, 0.6);
        } else {
            let w = rng.range(0.5, 1.6).min(u1 - u);
            s.b.rect(shade, f, u, u + w, v0, v1, 0.02);
            u += w + rng.range(0.2, 1.2);
        }
    }
}

/// Opening behind upright slats.
fn slats(s: &mut Stage, f: &Frame, [u0, u1, v0, v1]: [f32; 4], color: u32) {
    s.b.rect(s.p.glass(Glass::Shop), f, u0, u1, v0, v1, 0.03);
    if s.far() {
        return;
    }
    let wood = s.tint(Surface::SidingWood, color);
    let step = if s.near() { 0.28 } else { 0.9 };
    let n = ((u1 - u0) / step) as u32;
    let mut rng = Rng::at(u0, f.o.x);
    for i in 0..n {
        let u = u0 + (i as f32 + rng.range(0.2, 0.8)) * (u1 - u0) / n as f32;
        let w = step * 0.2;
        s.b.bar(
            wood,
            f,
            u - w,
            u + w,
            v0,
            v1,
            0.03,
            0.2,
            skip::BACK | skip::CAPS,
        );
    }
}

pub fn clyfford_still(s: &mut Stage) {
    let gray = 0xa39f97;
    let body = solid("ConcreteWall", "a39f97", "b2afa8");
    let upper = points(&[[-20.4, -18.1], [20.4, -18.0], [20.0, 18.0], [-20.4, 17.5]]);
    // The gallery floor overhangs a glazed corner toward Bannock Street.
    let lower = points(&[
        [-16.8, -18.0],
        [20.4, -18.0],
        [20.0, 18.0],
        [3.0, 17.8],
        [3.0, 14.0],
        [-16.8, 14.0],
    ]);
    s.volume(&body, &lower, [0.0, 4.0], RoofShape::Flat, 0.0);
    s.volume(&body, &upper, [3.9, 10.5], RoofShape::Flat, 0.0);
    let north = Frame::wall(Vec3::new(20.0, 18.0, 0.0), Vec3::new(-20.4, 17.6, 0.0));
    let west = Frame::wall(Vec3::new(-20.4, 17.5, 0.0), Vec3::new(-20.4, -18.1, 0.0));
    for (g, w) in sides(&upper, 9.0) {
        board_marks(s, &g, [0.0, w], [3.9, 10.45], gray);
    }
    for (g, w) in sides(&lower, 15.0) {
        if g.n.x > -0.5 && (g.n.y < 0.5 || g.o.y > 16.0) {
            board_marks(s, &g, [0.0, w], [0.0, 3.9], gray);
        }
    }
    // Lobby glass below the overhang, part of the front behind slats.
    let lobby = Frame::wall(Vec3::new(3.0, 14.0, 0.0), Vec3::new(-16.8, 14.0, 0.0));
    let street = Frame::wall(Vec3::new(-16.8, 14.0, 0.0), Vec3::new(-16.8, -18.0, 0.0));
    slats(s, &lobby, [0.2, 6.6, 0.1, 3.85], 0x7d6047);
    let glass = s.p.glass(Glass::Shop);
    let steel = s.paint(0x2c2d2e);
    for (g, u0, u1) in [(&lobby, 6.6, 19.7), (&street, 0.1, 17.0)] {
        s.b.rect(glass, g, u0, u1, 0.1, 3.85, 0.05);
        if !s.far() {
            let n = ((u1 - u0) / 2.2) as u32;
            for i in 0..=n {
                let u = u0 + (u1 - u0) * i as f32 / n as f32;
                s.b.bar(
                    steel,
                    g,
                    u - 0.05,
                    u + 0.05,
                    0.0,
                    3.85,
                    0.05,
                    0.16,
                    skip::BACK,
                );
            }
        }
    }
    slats(s, &north, [1.2, 7.2, 4.4, 8.0], 0x6d6256);
    slats(s, &west, [23.0, 29.5, 4.6, 7.6], 0x6d6256);
    let dark = s.p.glass(Glass::Office);
    for (g, u, v0, v1) in [(&north, 27.0, 5.1, 8.3), (&west, 3.0, 4.6, 8.6)] {
        s.b.rect(dark, g, u - 0.75, u + 0.75, v0, v1, 0.04);
        for [a, z] in [[u - 0.9, u - 0.75], [u + 0.75, u + 0.9]] {
            s.b.bar(steel, g, a, z, v0, v1, 0.0, 0.22, skip::BACK);
        }
    }
    // Skylight beams.
    if !s.far() {
        let beam = s.tint(Surface::MetalPanel, 0xc4c6c4);
        let row = Frame::ground(Vec3::ZERO, 0.0);
        for i in 0..9 {
            let v = -15.5 + i as f32 * 3.9;
            let from = if v < -2.0 { -13.0 } else { -6.0 };
            s.b.bar(beam, &row, from, 19.0, v, v + 0.7, 10.3, 11.0, skip::BACK);
        }
    }
    if s.near() {
        s.lamp(
            lobby.at(9.0, 3.3, 1.8),
            rtd_render::kelvin(3000.0),
            260.0,
            14.0,
        );
        s.lamp(
            street.at(5.0, 3.3, 1.8),
            rtd_render::kelvin(3000.0),
            200.0,
            12.0,
        );
    }
}

/// Steel ribs of the glass vault over the galleria, from `a` to `z`.
fn glass_vault(s: &mut Stage, a: Vec2, z: Vec2, half: f32, spring: f32) {
    let len = a.distance(z);
    let along = (z - a) / len;
    let across = along.perp();
    let white = s.paint(0xc6c8c4);
    let (step, segments) = match (s.near(), s.far()) {
        (true, _) => (3.0, 14),
        (_, false) => (6.0, 10),
        _ => (22.0, 6),
    };
    let r = if s.far() { 0.5 } else { 0.16 };
    let curve = arch([0.0, spring], half, segments);
    let at = |t: f32, p: [f32; 2]| (a + along * t + across * p[0]).extend(p[1]);
    let n = (len / step) as u32;
    for i in 0..=n {
        let t = len * i as f32 / n as f32;
        let path: Vec<Vec3> = curve.iter().map(|&p| at(t, p)).collect();
        s.b.pipe(white, &path, r, if s.near() { 5 } else { 3 });
    }
    for (i, &p) in curve.iter().enumerate() {
        let r = if i == 0 || i as u32 == segments {
            0.35
        } else {
            r * 0.6
        };
        s.b.tube(white, at(0.0, p), at(len, p), r, r, 4, false);
    }
    if s.near() {
        // Glazing bars between the ribs.
        for i in 0..n * 2 {
            let t = len * (i as f32 + 0.5) / (n * 2) as f32;
            let path: Vec<Vec3> = curve.iter().map(|&p| at(t, p)).collect();
            s.b.pipe(white, &path, 0.045, 3);
        }
    }
    if !s.far() {
        let posts = (len / 12.0) as u32;
        for i in 0..=posts {
            let t = len * i as f32 / posts as f32;
            for side in [-half, half] {
                let foot = at(t, [side, 0.0]);
                s.b.tube(white, foot, foot.with_z(spring), 0.35, 0.3, 8, false);
            }
        }
    }
}

/// Panel joints and piers of a cast wall.
fn cast_joints(s: &mut Stage, f: &Frame, w: f32, h: f32, bay: f32, color: u32) {
    if s.far() {
        return;
    }
    let wall = s.tint(Surface::ConcretePanel, color);
    let groove = wall.shaded(0.62);
    let n = (w / bay).round().max(1.0) as u32;
    for i in 0..=n {
        let u = (w * i as f32 / n as f32).clamp(0.5, w - 0.5);
        s.b.bar(wall, f, u - 0.45, u + 0.45, 0.0, h, 0.0, 0.35, skip::BACK);
    }
    if s.near() {
        let rows = (h / 3.6) as u32;
        for k in 1..=rows {
            let v = k as f32 * 3.6;
            s.b.rect(groove, f, 0.0, w, v - 0.04, v + 0.04, 0.012);
        }
    }
    s.b.bar(wall, f, 0.0, w, h - 1.4, h, 0.0, 0.5, skip::BACK);
}

pub fn buell_theatre(s: &mut Stage) {
    let (buff, height) = (0xb9a88e, 21.0);
    let ring = s.footprint(0);
    let body = solid("ConcretePanel", "b9a88e", "3a3b3d");
    s.volume(&body, &ring, [0.0, height], RoofShape::Flat, 0.0);
    for (g, w) in sides(&ring, 12.0) {
        let facing_galleria = g.n.x < -0.3 && g.n.y > 0.3;
        if facing_galleria {
            lobby_front(s, &g, w, height);
        } else {
            cast_joints(s, &g, w, height, 8.0, buff);
        }
    }
    glass_vault(
        s,
        Vec2::new(13.0, 100.0),
        Vec2::new(-111.0, -24.0),
        14.0,
        13.5,
    );
    if s.near() {
        for i in 0..7 {
            let t = i as f32 / 6.0;
            let at = Vec2::new(6.0, 93.0).lerp(Vec2::new(-104.0, -17.0), t);
            s.lamp(at.extend(12.5), rtd_render::kelvin(3300.0), 900.0, 26.0);
        }
    }
}

/// Glass lobby in a green steel frame, with balconies at each floor.
fn lobby_front(s: &mut Stage, f: &Frame, w: f32, h: f32) {
    let green = 0x3f6a58;
    let skin = s.paint(green);
    let cream = s.tint(Surface::ConcretePanel, 0xd8c79c);
    let out = 3.4;
    let g = f.moved(0.0, 0.0, out);
    let top = h - 3.0;
    s.b.bar(
        skin,
        f,
        2.0,
        w - 2.0,
        top - 0.6,
        top,
        0.0,
        out + 0.6,
        skip::BACK,
    );
    let wall = Curtain {
        glass: Glass::Shop,
        spandrel: skin,
        metal: rgb(green),
        bay: 1.8,
        story: 4.6,
        band: 0.5,
        fin: 0.14,
        fin_width: 0.1,
    };
    facades::curtain(
        &mut s.b,
        s.p,
        &g,
        [2.0, w - 2.0],
        [0.0, top - 0.6],
        &wall,
        s.detail,
    );
    if s.far() {
        return;
    }
    for i in 0..3 {
        let u = w * (0.2 + 0.3 * i as f32);
        for v in [4.4, 9.0] {
            s.b.bar(
                cream,
                &g,
                u - 2.6,
                u + 2.6,
                v,
                v + 1.0,
                0.0,
                1.8,
                skip::BACK,
            );
            if s.near() {
                s.b.bar(
                    skin,
                    &g,
                    u - 2.6,
                    u + 2.6,
                    v + 1.35,
                    v + 1.42,
                    1.72,
                    1.78,
                    0,
                );
            }
        }
    }
    let at = [w / 2.0, 3.55, 0.35];
    neon::letters(
        s,
        &g,
        at,
        Font::Sans,
        0.75,
        Some(Glow::Red),
        0xd03028,
        "THE BUELL THEATRE",
    );
}

/// One side of the Municipal Auditorium of 1908: arcade, piano nobile, attic
/// windows, and pavilions with round gables.
fn auditorium_side(s: &mut Stage, f: &Frame, w: f32, pavilions: [bool; 2]) {
    let brick = s.tint(Surface::BrickTan, 0xb79d76);
    let stone = s.tint(Surface::ConcretePanel, 0xc2ab84);
    let dark = s.p.glass(Glass::Dark);
    s.b.bar(stone, f, 0.0, w, 0.0, 1.3, 0.0, 0.35, skip::BACK);
    s.b.bar(stone, f, 0.0, w, 6.2, 6.8, 0.0, 0.3, skip::BACK);
    facades::cornice(
        &mut s.b,
        f,
        stone,
        [0.0, w],
        14.4,
        &[(0.5, 0.2), (0.6, 0.35), (0.5, 1.0), (0.35, 1.3)],
    );
    if s.near() {
        facades::dentils(&mut s.b, f, stone, [0.0, w], 14.95, [0.35, 0.5, 0.9]);
        // Courses of the rusticated ground floor.
        for k in 0..8 {
            let v = 1.9 + k as f32 * 0.55;
            s.b.rect(stone.shaded(0.6), f, 0.0, w, v, v + 0.05, 0.012);
        }
    }
    let pav = 7.4;
    let (a, z) = (
        if pavilions[0] { pav } else { 0.6 },
        if pavilions[1] { w - pav } else { w - 0.6 },
    );
    let n = ((z - a) / 5.2).round().max(1.0) as u32;
    let sides = if s.near() { 10 } else { 5 };
    let mut bays: Vec<(f32, f32)> = (0..n)
        .map(|i| (a + (z - a) * (i as f32 + 0.5) / n as f32, 0.0))
        .collect();
    for (on, u) in [(pavilions[0], pav / 2.0), (pavilions[1], w - pav / 2.0)] {
        if !on {
            continue;
        }
        let d = 0.8;
        let g = f.moved(0.0, 0.0, d);
        s.b.bar(
            brick,
            f,
            u - pav / 2.0,
            u + pav / 2.0,
            0.0,
            17.6,
            -0.4,
            d,
            skip::BACK,
        );
        s.b.bar(
            stone,
            &g,
            u - pav / 2.0,
            u + pav / 2.0,
            0.0,
            1.3,
            0.0,
            0.3,
            skip::BACK,
        );
        facades::cornice(
            &mut s.b,
            &g,
            stone,
            [u - pav / 2.0, u + pav / 2.0],
            14.4,
            &[(0.5, 0.2), (0.6, 0.35), (0.5, 1.0), (0.35, 1.3)],
        );
        if !s.far() {
            for e in [u - pav / 2.0, u + pav / 2.0 - 1.1] {
                for k in 0..18 {
                    let v = 1.4 + k as f32 * 0.72;
                    s.b.bar(stone, &g, e, e + 1.1, v, v + 0.58, 0.0, 0.14, skip::BACK);
                }
            }
        }
        // Round gable with a cartouche.
        let c = [u, 17.2];
        let gable = f.moved(0.0, 0.0, d - 0.1);
        arched_panel(&mut s.b, brick, &gable, c, 5.6, 17.6, 0.0, sides * 2);
        arched_panel(
            &mut s.b,
            brick,
            &gable.flipped(),
            [-u, 17.2],
            5.6,
            17.6,
            0.9,
            sides * 2,
        );
        archivolt(
            &mut s.b,
            stone,
            &gable,
            c,
            5.4,
            17.6,
            0.6,
            [-0.9, 0.5],
            sides * 2,
        );
        s.b.disc(stone, gable.at(u, 18.1, 0.2), f.n, 1.25, sides * 2);
        s.b.disc(dark, gable.at(u, 18.1, 0.24), f.n, 0.75, sides * 2);
        bays.push((u, d));
    }
    for (u, d) in bays {
        let g = f.moved(0.0, 0.0, d);
        arched_panel(&mut s.b, dark.into(), &g, [u, 1.4], 2.1, 3.9, 0.04, sides);
        arched_panel(&mut s.b, dark.into(), &g, [u, 7.6], 1.7, 9.9, 0.04, sides);
        s.b.rect(dark, &g, u - 0.65, u + 0.65, 12.2, 13.7, 0.04);
        if s.far() {
            continue;
        }
        archivolt(
            &mut s.b,
            stone,
            &g,
            [u, 1.3],
            2.1,
            3.9,
            0.45,
            [0.0, 0.22],
            sides,
        );
        archivolt(
            &mut s.b,
            stone,
            &g,
            [u, 7.5],
            1.7,
            9.9,
            0.32,
            [0.0, 0.25],
            sides,
        );
        s.b.bar(stone, &g, u - 1.3, u + 1.3, 7.2, 7.5, 0.0, 0.4, skip::BACK);
        s.b.bar(
            stone,
            &g,
            u - 0.95,
            u + 0.95,
            11.9,
            12.15,
            0.0,
            0.2,
            skip::BACK,
        );
        s.b.bar(
            stone,
            &g,
            u - 0.95,
            u + 0.95,
            13.7,
            13.95,
            0.0,
            0.2,
            skip::BACK,
        );
        if s.near() {
            let bar = s.paint(0x4a4438);
            for v in [8.7, 9.8] {
                s.b.rect(bar, &g, u - 0.85, u + 0.85, v, v + 0.07, 0.06);
            }
            s.b.rect(bar, &g, u - 0.04, u + 0.04, 7.6, 10.7, 0.06);
            s.b.rect(bar, &g, u - 0.04, u + 0.04, 12.2, 13.7, 0.06);
            s.b.rect(bar, &g, u - 0.05, u + 0.05, 1.4, 4.9, 0.06);
        }
    }
}

pub fn ellie_caulkins(s: &mut Stage) {
    let ring = s.footprint(0);
    let brick = solid("BrickTan", "b79d76", "9b95a0");
    s.volume(&brick, &ring, [0.0, 17.6], RoofShape::Flat, 0.0);
    // Stage house.
    let deep = Frame::facing(Vec3::new(9.0, -8.0, 0.0), 45f32.to_radians());
    let tower = solid("Stucco", "c0ab88", "a9a4a8");
    s.block(&tower, &deep, [-20.0, 20.0], [16.0, 25.0], [-9.0, 9.0]);
    let (east, north, west) = (
        Vec3::new(48.5, -8.4, 0.0),
        Vec3::new(-8.5, 48.3, 0.0),
        Vec3::new(-48.6, 8.4, 0.0),
    );
    let street = Frame::wall(east, north);
    let galleria = Frame::wall(north, west);
    auditorium_side(s, &street, east.distance(north), [true, true]);
    let w = north.distance(west);
    auditorium_side(s, &galleria, w, [true, true]);
    if s.near() {
        let at = [w / 2.0, 14.98, 0.42];
        sign(
            s,
            &galleria,
            at,
            Font::Sans,
            0.5,
            0x6b5a3a,
            "AUDITORIUM · MCMVII",
        );
        for i in 0..8 {
            let u = 8.0 + i as f32 * 9.2;
            let (at, to) = (street.at(u, 0.6, 2.6), street.at(u, 12.0, 0.0));
            s.floodlight(at, to, 900.0);
        }
    }
    let stone = s.tint(Surface::ConcretePanel, 0xb0a48e);
    stairs(&mut s.b, stone, &galleria, [12.0, w - 12.0], 0.9, 2.4, 5);
}

pub fn aquarium(s: &mut Stage) {
    let brick = solid("BrickTan", "b07c5a", "c9c6bf");
    let main = points(&[
        [-33.4, -4.6],
        [-37.0, -6.7],
        [-25.8, -26.2],
        [-22.1, -24.1],
        [-18.5, -30.5],
        [-6.9, -23.8],
        [-1.9, -32.4],
        [5.9, -45.9],
        [29.9, -22.7],
        [-3.2, 47.2],
        [-8.9, 43.8],
        [-11.2, 47.8],
        [-33.9, 35.0],
        [-31.4, 30.5],
        [-48.0, 21.1],
    ]);
    s.volume(&brick, &main, [0.0, 15.5], RoofShape::Flat, 0.0);
    let band = s.tint(Surface::BrickTan, 0x8f5f44);
    let base = s.tint(Surface::ConcreteWall, 0xb5afa4);
    if !s.far() {
        for (g, w) in sides(&main, 6.0) {
            s.b.bar(base, &g, 0.0, w, 0.0, 1.0, 0.0, 0.1, skip::BACK);
            for v in [4.0, 8.0, 12.0] {
                s.b.rect(band, &g, 0.0, w, v, v + 0.25, 0.02);
            }
            s.b.bar(band, &g, 0.0, w, 14.9, 15.55, 0.0, 0.18, skip::BACK);
        }
    }
    // Greenhouses over the exhibits, on concrete bases.
    let turn = 29.5f32.to_radians();
    let glazing = Finish {
        pattern: Pattern::Curtain,
        surface: "MetalPanel".into(),
        color: "b9bfc2".into(),
        frame: "c4c9cb".into(),
        glass: "Blue".into(),
        bay: 1.5,
        story: 1.9,
        window: [1.5, 1.8],
        fin: [0.08, 0.08],
        roof: Some("8fa0a4".into()),
        ..Finish::default()
    };
    let plinth = solid("ConcretePanel", "b9b3a8", "8a8780");
    let metal = s.paint(0xc4c9cb);
    for (c, half) in [([-17.0, 31.3], [13.2, 11.3]), ([-17.0, -8.5], [13.5, 11.5])] {
        let g = Frame::facing(
            Vec3::new(c[0], c[1], 0.0),
            turn + std::f32::consts::FRAC_PI_2,
        );
        let (u, d) = ([-half[0], half[0]], [-half[1], half[1]]);
        s.block(&plinth, &g, u, [0.0, 5.4], d);
        s.block(&glazing, &g, u, [5.4, 20.0], d);
        if !s.far() {
            for (a, k) in [(half[0], 0), (half[1], 1)] {
                let n = (a / 1.5) as i32;
                for i in -n..=n {
                    let x = i as f32 * a / n as f32;
                    let (u, d) = if k == 0 {
                        ([x - 0.07, x + 0.07], d)
                    } else {
                        (u, [x - 0.07, x + 0.07])
                    };
                    s.b.bar(metal, &g, u[0], u[1], 20.0, 20.5, d[0], d[1], skip::BOTTOM);
                }
            }
        }
        let sides = [(0.0, half[1]), (std::f32::consts::PI, half[1])];
        for (a, out) in sides {
            let front = g.turned(a).moved(0.0, 0.0, out);
            if front.n.y > 0.0 {
                aquarium_sign(s, &front, [half[0] - 5.0, 16.6, 0.4], 2.0);
            }
        }
    }
    aquarium_lobby(s);
    // Metal fish and the name on the west wall.
    let west = Frame::wall(Vec3::new(-48.0, 21.1, 0.0), Vec3::new(-33.4, -4.6, 0.0));
    aquarium_sign(s, &west, [13.0, 10.2, 0.4], 2.3);
    if s.near() {
        let silver = s.paint(0xd8dad8);
        for i in 0..5 {
            let (u, v) = (7.0 + i as f32 * 2.6, 13.4 - i as f32 * 0.25);
            let p = |x: f32, y: f32| west.at(u + x, v + y, 0.3);
            s.b.quad(
                silver,
                [p(-0.9, 0.0), p(0.0, -0.38), p(0.8, 0.0), p(0.0, 0.42)],
            );
            s.b.tri(silver, [p(0.7, 0.0), p(1.3, -0.4), p(1.25, 0.45)]);
        }
    }
}

fn aquarium_sign(s: &mut Stage, f: &Frame, at: [f32; 3], h: f32) {
    let text = "Aquarium";
    let back = f.moved(0.0, 0.0, -0.06);
    neon::letters(s, &back, at, Font::Script, h * 1.06, None, 0x1b3f78, text);
    neon::letters(s, f, at, Font::Script, h, Some(Glow::Blue), 0x3f8fd8, text);
}

/// Curved glass lobby below a deep metal brim.
fn aquarium_lobby(s: &mut Stage) {
    let ring = points(&[
        [5.9, -45.9],
        [18.0, -34.2],
        [29.9, -22.7],
        [39.5, -20.0],
        [45.8, -13.6],
        [48.0, -7.5],
        [47.9, 0.0],
        [46.1, 7.1],
        [42.8, 12.6],
        [36.5, 20.6],
        [34.0, 27.0],
        [33.5, 35.2],
        [32.5, 41.1],
        [29.3, 45.8],
        [24.6, 48.6],
        [18.5, 50.3],
        [10.2, 49.8],
        [4.1, 48.2],
        [-2.0, 45.2],
    ]);
    let glass = Finish {
        pattern: Pattern::Curtain,
        surface: "MetalPanel".into(),
        color: "9aa3a6".into(),
        frame: "aab2b5".into(),
        glass: "Shop".into(),
        bay: 2.0,
        story: 2.6,
        window: [2.0, 2.5],
        fin: [0.14, 0.08],
        roof: Some("55585a".into()),
        ..Finish::default()
    };
    s.volume(&glass, &ring, [0.0, 11.4], RoofShape::Flat, 0.0);
    let silver = s.tint(Surface::MetalPanel, 0xb4bbbe);
    let brim = inset(&ring, -2.6);
    s.b.slab(silver, &polygon(&brim), 11.4, 12.2);
    let blue = s.paint(0x2f74b8);
    for (g, w) in sides(&ring, 4.0) {
        if g.n.x < -0.2 {
            continue;
        }
        s.b.bar(blue, &g, 0.0, w, 4.5, 5.4, 0.0, 1.7, skip::BACK);
        if s.far() {
            continue;
        }
        let n = (w / 2.4).round().max(1.0) as u32;
        for i in 0..n {
            let u = w * (i as f32 + 0.5) / n as f32;
            s.b.bar(
                silver,
                &g,
                u - 0.06,
                u + 0.06,
                10.6,
                11.4,
                0.0,
                2.4,
                skip::BACK,
            );
        }
        if s.near() {
            let u = w / 2.0;
            s.lamp(g.at(u, 6.3, 1.4), [0.25, 0.55, 1.0], 160.0, 11.0);
        }
    }
    let front = Frame::wall(Vec3::new(24.6, 48.6, 0.0), Vec3::new(10.2, 49.8, 0.0));
    aquarium_sign(s, &front, [7.2, 9.4, 3.2], 2.6);
    let small = [7.2, 8.6, 3.2];
    neon::letters(
        s,
        &front,
        small,
        Font::Sans,
        0.5,
        Some(Glow::Blue),
        0x3f8fd8,
        "AN UNDERWATER ADVENTURE",
    );
}

/// Square turret with an open top, a hipped cap, and a flagpole.
fn turret(s: &mut Stage, c: Vec2, half: f32, [floor, eave]: [f32; 2], open: bool) {
    let white = s.tint(Surface::SidingPainted, 0xe9e6dc);
    let shingle = s.tint(Surface::RoofShingle, 0x6a5142);
    let f = Frame::facing(c.extend(0.0), std::f32::consts::PI);
    let at = |h: f32| super::stage::plan(&f, [-h, h], [-h, h]);
    let clap = solid("SidingPainted", "b8937c", "6a625a");
    s.volume(&clap, &at(half), [0.0, floor], RoofShape::Flat, 0.0);
    s.b.band(shingle, &at(half + 0.05), floor - 1.6, floor);
    let post = if open { 0.16 } else { 0.45 };
    for q in 0..4 {
        let g = f
            .turned(q as f32 * std::f32::consts::FRAC_PI_2)
            .moved(0.0, 0.0, half);
        s.b.bar(
            white,
            &g,
            -half - 0.15,
            half + 0.15,
            floor,
            floor + 0.2,
            -0.3,
            0.15,
            0,
        );
        if s.far() {
            s.b.rect(shingle, &g, -half, half, floor, eave, 0.0);
            continue;
        }
        s.b.bar(
            white,
            &g,
            -half,
            half,
            floor + 0.75,
            floor + 0.85,
            -0.1,
            0.0,
            0,
        );
        let skin = if open { white } else { shingle };
        for u in [-half, half - post] {
            s.b.bar(skin, &g, u, u + post, floor, eave, -post, 0.0, 0);
        }
        s.b.bar(skin, &g, -0.12, 0.12, floor, eave, -0.12, 0.0, 0);
        s.b.bar(skin, &g, -half, half, eave - 0.4, eave, -0.2, 0.0, 0);
    }
    let cap = solid("RoofShingle", "7a7066", "7a7066");
    s.volume(
        &cap,
        &at(half + 0.9),
        [eave, eave + 1.7],
        RoofShape::Pyramidal,
        1.6,
    );
    let pole = s.paint(0xd8d8d4);
    s.b.tube(
        pole,
        c.extend(eave + 1.4),
        c.extend(eave + 6.4),
        0.05,
        0.03,
        5,
        false,
    );
}

pub fn chautauqua(s: &mut Stage) {
    let clap = solid("SidingPainted", "b8937c", "8b857c");
    let ring = s.footprint(0);
    let hall = solid("SidingPainted", "b8937c", "e6e6e2");
    let trim = s.tint(Surface::SidingPainted, 0xece9df);
    s.volume(&clap, &ring, [0.0, 5.6], RoofShape::Flat, 0.0);
    let nave = points(&[[-10.0, -18.0], [16.5, -18.0], [16.8, 18.0], [-10.0, 18.0]]);
    s.volume(&hall, &nave, [0.0, 11.5], RoofShape::Hipped, 4.2);
    let front = points(&[[-19.8, -9.3], [0.0, -9.6], [0.0, 10.4], [-19.4, 10.7]]);
    s.volume(&hall, &front, [0.0, 9.0], RoofShape::Flat, 0.0);
    let f = Frame::wall(Vec3::new(-19.4, 10.8, 0.0), Vec3::new(-20.0, -9.4, 0.0));
    let w = 20.2;
    let mid = w / 2.0;
    let gable = f.moved(0.0, 0.0, 0.6);
    let body = s.tint(Surface::SidingPainted, 0xb8937c);
    let shingle = s.tint(Surface::RoofShingle, 0x7a7066);
    s.b.bar(trim, &f, 3.6, w - 3.6, 8.6, 9.0, -0.4, 0.5, 0);
    pediment(
        &mut s.b,
        trim,
        &gable,
        [3.6, w - 3.6],
        9.0,
        3.6,
        [-20.0, 0.1],
    );
    s.b.tri(
        body,
        [
            gable.at(4.4, 9.05, -0.38),
            gable.at(w - 4.4, 9.05, -0.38),
            gable.at(mid, 12.2, -0.38),
        ],
    );
    for (a, z) in [(3.4, mid), (mid, w - 3.4)] {
        let h = |u: f32| 9.8 + 3.6 * (1.0 - (u - mid).abs() / (mid - 3.6));
        s.b.quad(
            shingle,
            [
                gable.at(a, h(a), 0.12),
                gable.at(z, h(z), 0.12),
                gable.at(z, h(z), -19.0),
                gable.at(a, h(a), -19.0),
            ],
        );
    }
    // Round windows, and three arched doors below the name board.
    let dark = s.p.glass(Glass::Home);
    let round = if s.near() { 18 } else { 9 };
    for (u, v, r) in [
        (mid - 4.0, 7.5, 0.7),
        (mid, 7.5, 0.7),
        (mid + 4.0, 7.5, 0.7),
        (mid, 10.6, 0.75),
    ] {
        let d = if v > 9.0 { 0.24 } else { 0.03 };
        s.b.disc(trim, f.at(u, v, d), f.n, r + 0.18, round);
        s.b.disc(dark, f.at(u, v, d + 0.02), f.n, r, round);
    }
    s.b.bar(
        trim,
        &f,
        mid - 6.0,
        mid + 6.0,
        4.9,
        6.1,
        0.0,
        0.18,
        skip::BACK,
    );
    s.b.rect(body, &f, mid - 5.6, mid + 5.6, 5.1, 5.9, 0.19);
    let door = s.tint(Surface::SidingPainted, 0xb08a72);
    for u in [mid - 3.7, mid, mid + 3.7] {
        s.b.rect(trim, &f, u - 1.8, u + 1.8, 0.0, 4.9, 0.06);
        arched_panel(&mut s.b, door, &f, [u, 0.1], 2.7, 3.1, 0.08, round / 2);
        if !s.far() {
            archivolt(
                &mut s.b,
                trim,
                &f,
                [u, 0.0],
                2.7,
                3.1,
                0.3,
                [0.05, 0.25],
                round / 2,
            );
            s.b.rect(trim, &f, u - 1.35, u + 1.35, 3.0, 3.2, 0.12);
        }
    }
    for y in [8.7, -7.4] {
        turret(s, Vec2::new(-18.0, y), 1.95, [9.4, 12.0], false);
    }
    for y in [21.0, -20.4] {
        turret(s, Vec2::new(-3.6, y), 1.7, [5.8, 8.6], true);
    }
    if !s.far() {
        // Balustrades and blind arches of the angled wings.
        for (g, w) in sides(&ring, 20.0) {
            if g.n.x > -0.3 || w < 20.5 {
                continue;
            }
            s.b.bar(trim, &g, 0.0, w, 5.0, 5.7, 0.0, 0.3, skip::BACK);
            s.b.bar(trim, &g, 0.0, w, 6.5, 6.65, -0.1, 0.1, 0);
            let n = (w / 3.0) as u32;
            for i in 0..n {
                let u = w * (i as f32 + 0.5) / n as f32;
                s.b.bar(trim, &g, u - 1.5, u - 1.35, 5.6, 6.6, -0.1, 0.1, 0);
                arched_panel(&mut s.b, door, &g, [u, 0.4], 1.9, 3.0, 0.03, round / 2);
                archivolt(
                    &mut s.b,
                    trim,
                    &g,
                    [u, 0.4],
                    1.9,
                    3.0,
                    0.22,
                    [0.0, 0.12],
                    round / 2,
                );
            }
        }
        // Stone piers of the gate.
        let rock = s.tint(Surface::Stone, 0xa8806a);
        for u in [mid - 2.6, mid + 2.6] {
            s.b.bar(
                rock,
                &f,
                u - 0.7,
                u + 0.7,
                -1.0,
                2.1,
                6.0,
                7.2,
                skip::BOTTOM,
            );
        }
        for [a, z] in [[mid - 9.0, mid - 3.3], [mid + 3.3, mid + 9.0]] {
            s.b.bar(rock, &f, a, z, -1.0, 0.8, 6.3, 6.9, skip::BOTTOM);
        }
    }
    if s.near() {
        for u in [mid - 5.6, mid + 5.6] {
            s.lamp(f.at(u, 3.4, 0.9), rtd_render::kelvin(2700.0), 130.0, 10.0);
        }
    }
}

/// Dark louvers over glass, in a frame of steel.
fn louvers(s: &mut Stage, f: &Frame, [u0, u1, v0, v1]: [f32; 4], step: f32) {
    s.b.rect(s.p.glass(Glass::Office), f, u0, u1, v0, v1, 0.03);
    if s.far() {
        return;
    }
    let blade = s.paint(0x34383b);
    let step = if s.near() { step } else { step * 2.0 };
    let n = ((v1 - v0) / step) as u32;
    for i in 0..n {
        let v = v0 + (i as f32 + 0.3) * (v1 - v0) / n as f32;
        s.b.bar(blade, f, u0, u1, v, v + step * 0.42, 0.05, 0.4, skip::BACK);
    }
}

pub fn history_colorado(s: &mut Stage) {
    let stone = solid("ConcretePanel", "cdbfa6", "8f8c86");
    let ring = s.footprint(0);
    s.volume(&stone, &ring, [0.0, 11.0], RoofShape::Flat, 0.0);
    let panel = Finish {
        pattern: Pattern::Curtain,
        surface: "MetalPanel".into(),
        color: "8d959a".into(),
        frame: "a7adb0".into(),
        glass: "Office".into(),
        bay: 1.6,
        story: 4.2,
        window: [1.6, 2.4],
        ..Finish::default()
    };
    let rear = points(&[[-8.0, 2.0], [38.6, 2.0], [38.8, 31.5], [-8.0, 31.6]]);
    s.volume(&panel, &rear, [10.9, 18.5], RoofShape::Flat, 0.0);
    let tower = points(&[[-32.4, 4.0], [-7.8, 4.0], [-7.8, 31.7], [-32.4, 31.7]]);
    s.volume(&stone, &tower, [0.0, 22.5], RoofShape::Flat, 0.0);
    // Broadway: a tall louvered window in the tower, and a clerestory below a
    // roof that flies past the corner.
    let west = Frame::wall(Vec3::new(-32.4, 31.7, 0.0), Vec3::new(-32.4, 4.0, 0.0));
    louvers(s, &west, [8.0, 21.0, 1.2, 20.6], 0.62);
    let street = Frame::wall(Vec3::new(-34.4, 4.0, 0.0), Vec3::new(-34.6, -15.6, 0.0));
    let along = sides(&ring, 30.0).into_iter().filter(|(g, _)| g.n.y < -0.9);
    let avenue = along.map(|(g, _)| g).next().unwrap_or(street);
    let upper = points(&[[-32.0, -26.0], [34.0, -25.0], [34.0, 4.0], [-31.0, 4.0]]);
    let glass = solid("MetalPanel", "4a4f52", "8f8c86");
    s.volume(&glass, &upper, [10.9, 14.6], RoofShape::Flat, 0.0);
    for (g, w) in sides(&upper, 10.0) {
        if g.n.y < 0.5 {
            louvers(s, &g, [0.6, w - 0.6, 11.2, 13.6], 0.5);
        }
    }
    let soffit = s.tint(Surface::MetalPanel, 0x7a7d7e);
    let wing = points(&[[-42.0, -32.0], [37.0, -29.5], [36.0, 5.0], [-34.5, 5.0]]);
    s.b.slab(soffit, &polygon(&wing), 14.9, 15.4);
    if !s.far() {
        let post = s.paint(0xb8bbba);
        for i in 0..5 {
            let at = Vec3::new(-34.0 + i as f32 * 0.6, 2.0 - i as f32 * 6.6, 10.9);
            s.b.tube(post, at, at.with_z(14.9), 0.18, 0.18, 8, false);
        }
    }
    // Entrance, framed in red wood.
    let wood = s.tint(Surface::SidingWood, 0x7c3a28);
    let shop = s.p.glass(Glass::Shop);
    s.b.rect(shop, &street, 1.0, 18.6, 0.3, 4.4, 0.05);
    s.b.rect(shop, &avenue, 14.0, 34.0, 0.6, 4.2, 0.05);
    if !s.far() {
        let steel = s.paint(0x3a3d40);
        for (g, u0, u1) in [(&street, 1.0, 18.6), (&avenue, 14.0, 34.0)] {
            let n = ((u1 - u0) / 1.9) as u32;
            for i in 0..=n {
                let u = u0 + (u1 - u0) * i as f32 / n as f32;
                s.b.bar(
                    steel,
                    g,
                    u - 0.05,
                    u + 0.05,
                    0.3,
                    4.4,
                    0.05,
                    0.16,
                    skip::BACK,
                );
            }
        }
        for [a, z, v0, v1] in [
            [6.0, 7.2, 0.0, 4.6],
            [12.6, 13.8, 0.0, 4.6],
            [6.0, 13.8, 4.0, 4.8],
        ] {
            s.b.bar(wood, &street, a, z, v0, v1, 0.05, 1.2, skip::BACK);
        }
        // Joints of the stone, and a banner by the corner.
        let joint = s.tint(Surface::ConcretePanel, 0xa99c86);
        if s.near() {
            for (g, w) in sides(&ring, 12.0) {
                for k in 1..12 {
                    s.b.rect(
                        joint,
                        &g,
                        0.0,
                        w,
                        k as f32 * 0.92,
                        k as f32 * 0.92 + 0.02,
                        0.01,
                    );
                }
            }
        }
        let corner = Frame::wall(Vec3::new(-34.6, -15.6, 0.0), Vec3::new(-38.9, -29.0, 0.0));
        s.b.bar(
            s.paint(0x7c2f22),
            &corner,
            5.0,
            8.4,
            5.2,
            10.2,
            0.0,
            0.3,
            skip::BACK,
        );
        let at = [6.7, 8.6, 0.32];
        sign(s, &corner, at, Font::Sans, 0.42, 0xf0e4c8, "HISTORY");
        sign(
            s,
            &corner,
            [6.7, 7.9, 0.32],
            Font::Sans,
            0.34,
            0xf0e4c8,
            "COLORADO",
        );
    }
    if s.near() {
        s.lamp(
            street.at(10.0, 3.7, 1.6),
            rtd_render::kelvin(3600.0),
            380.0,
            16.0,
        );
        s.lamp(
            west.at(14.0, 9.0, 1.5),
            rtd_render::kelvin(3600.0),
            260.0,
            14.0,
        );
    }
}

pub fn stadium_arena(s: &mut Stage) {
    let ring = s.footprint(0);
    let tan = Finish {
        pattern: Pattern::Grid,
        bay: 5.4,
        story: 4.8,
        window: [2.2, 1.9],
        frame: "e8e2d0".into(),
        lights: 2,
        ..solid("BrickPainted", "cfb88a", "8a8a80")
    };
    s.volume(&tan, &ring, [0.0, 10.5], RoofShape::Flat, 0.0);
    // Eight-sided roof over the ring, with a lantern.
    let c = Vec2::new(-27.0, -16.0);
    let eight = super::stage::circle(c, 41.0, 8, std::f32::consts::PI / 8.0);
    let drum = solid("SidingPainted", "c4b48c", "7f8a80");
    s.volume(&drum, &eight, [10.4, 19.0], RoofShape::Pyramidal, 5.6);
    let trim = s.tint(Surface::Stucco, 0xe2d2ac);
    for (g, w) in sides(&ring, 5.0) {
        s.b.bar(trim, &g, 0.0, w, 9.7, 10.7, -0.3, 0.35, 0);
        s.b.bar(trim, &g, 0.0, w, 4.7, 5.0, 0.0, 0.15, skip::BACK);
    }
    // Pavilions with hipped caps and flags, at the turns of the south front.
    let roof = solid("RoofShingle", "8a8a80", "8a8a80");
    let body = solid("BrickPainted", "cfb88a", "8a8a80");
    let flags = [0x2a4a8c, 0xb03038, 0xd8b030, 0x2a4a8c, 0xb03038];
    let places = [
        [-73.0, -61.0],
        [-55.4, -81.0],
        [-28.0, -83.0],
        [-0.5, -80.0],
        [16.0, -58.0],
    ];
    for (i, p) in places.into_iter().enumerate() {
        let f = Frame::facing(Vec3::new(p[0], p[1], 0.0), -std::f32::consts::FRAC_PI_2);
        let half = 2.6;
        s.block(&body, &f, [-half, half], [0.0, 13.0], [-half, half]);
        let eave = super::stage::plan(&f, [-half - 0.7, half + 0.7], [-half - 0.7, half + 0.7]);
        s.volume(&roof, &eave, [13.0, 15.0], RoofShape::Pyramidal, 1.9);
        if !s.far() {
            let g = f.moved(0.0, 0.0, half);
            let dark = s.p.glass(Glass::Dark);
            for v in [6.4, 1.6] {
                s.b.rect(dark, &g, -0.9, 0.9, v, v + 2.2, 0.03);
            }
            super::forms::flag(s, f.at(0.0, 14.8, 0.0), 5.0, flags[i], [flags[i], flags[i]]);
        }
    }
    let front = Frame::wall(Vec3::new(-55.2, -83.0, 0.0), Vec3::new(-0.1, -82.0, 0.0));
    for (u, t) in [(13.0, "STADIUM"), (41.0, "ARENA")] {
        sign(s, &front, [u, 8.3, 0.16], Font::Sans, 0.95, 0x4a3524, t);
    }
}

pub fn governors_residence(s: &mut Stage) {
    let brick = Finish {
        pattern: Pattern::Grid,
        bay: 3.6,
        story: 4.3,
        window: [1.25, 2.3],
        frame: "ece7da".into(),
        lights: 2,
        ..solid("BrickRed", "c47e66", "6f665c")
    };
    let hall = points(&[[-11.5, -13.9], [15.4, -11.8], [15.5, 15.9], [-11.8, 15.8]]);
    s.volume(&brick, &hall, [0.0, 12.8], RoofShape::Hipped, 3.8);
    let white = s.tint(Surface::Stucco, 0xeeeade);
    let round = s.sides(0.45);
    for (g, w) in sides(&hall, 6.0) {
        facades::cornice(
            &mut s.b,
            &g,
            white,
            [0.0, w],
            8.2,
            &[(0.45, 0.15), (0.35, 0.7), (0.2, 0.9)],
        );
        if s.near() {
            facades::dentils(&mut s.b, &g, white, [0.0, w], 8.35, [0.16, 0.24, 0.45]);
        }
        s.b.bar(white, &g, 0.0, w, 0.0, 0.8, 0.0, 0.12, skip::BACK);
        for u in [0.45, w - 0.45] {
            s.b.bar(white, &g, u - 0.4, u + 0.4, 0.8, 8.2, 0.0, 0.2, skip::BACK);
        }
    }
    // Portico of four columns to the west, and the door on 8th Avenue.
    let west = Frame::wall(Vec3::new(-11.7, 9.0, 0.0), Vec3::new(-11.6, -5.0, 0.0));
    for i in 0..4 {
        let at = west.at(1.2 + i as f32 * 3.87, 0.6, 3.6);
        super::forms::column(&mut s.b, white, at, 0.42, 7.6, round, false);
    }
    s.b.bar(white, &west, 0.2, 13.8, 0.0, 0.6, 0.0, 4.2, skip::BACK);
    s.b.bar(white, &west, 0.2, 13.8, 8.2, 9.2, 0.0, 4.3, skip::BACK);
    pediment(&mut s.b, white, &west, [0.2, 13.8], 9.2, 2.5, [-9.5, 4.4]);
    let north = Frame::wall(Vec3::new(5.5, 15.9, 0.0), Vec3::new(-3.0, 15.85, 0.0));
    s.b.bar(white, &north, 0.6, 7.9, 4.3, 4.8, 0.0, 2.4, skip::BACK);
    for u in [1.1, 2.0, 6.5, 7.4] {
        let at = north.at(u, 0.3, 2.0);
        super::forms::column(&mut s.b, white, at, 0.22, 4.0, round, false);
    }
    s.b.bar(white, &north, 0.6, 7.9, 0.0, 0.3, 0.0, 3.2, skip::BACK);
    s.b.bar(white, &north, 0.7, 7.8, 5.6, 5.75, 2.1, 2.3, 0);
    pediment(&mut s.b, white, &north, [1.2, 7.3], 9.2, 1.7, [-6.5, 0.9]);
    arched_panel(
        &mut s.b,
        s.p.glass(Glass::Home).into(),
        &north,
        [4.25, 0.3],
        1.8,
        2.7,
        0.04,
        8,
    );
    let red = s.tint(Surface::BrickRed, 0xc47e66);
    for (x, y) in [(-9.6, 4.0), (13.4, 3.0), (13.4, -6.0)] {
        let base = Vec3::new(x, y, 8.0);
        s.b.cuboid(
            red,
            base - Vec3::new(0.6, 1.0, 0.0),
            base + Vec3::new(0.6, 1.0, 7.2),
        );
    }
    // Dormers over the door.
    for u in [0.4, 8.1] {
        let g = north.moved(u, 0.0, -2.2);
        s.b.bar(white, &g, -0.9, 0.9, 9.4, 11.4, -2.4, 0.0, skip::BACK);
        s.b.rect(s.p.glass(Glass::Home), &g, -0.5, 0.5, 9.8, 11.2, 0.03);
        pediment(&mut s.b, white, &g, [-1.05, 1.05], 11.4, 0.6, [-2.4, 0.2]);
    }
    // Conservatory to the south.
    let palm = Finish {
        pattern: Pattern::Curtain,
        surface: "SidingPainted".into(),
        color: "e9e6da".into(),
        frame: "f0ede2".into(),
        glass: "Home".into(),
        bay: 1.3,
        story: 4.4,
        window: [1.3, 4.0],
        fin: [0.16, 0.16],
        roof: Some("d8d5ca".into()),
        ..Finish::default()
    };
    let bow = points(&[
        [-5.8, -13.9],
        [-5.7, -17.4],
        [-2.8, -19.7],
        [-0.3, -19.9],
        [2.6, -18.6],
        [3.6, -17.5],
        [3.6, -13.9],
    ]);
    s.volume(&palm, &bow, [0.0, 4.9], RoofShape::Flat, 0.0);
    s.b.band(white, &inset(&bow, -0.25), 4.7, 5.3);
}

/// Roof that tilts up toward the street: `outer` and `inner` edges in order
/// from one end to the other, at heights `[outer, inner]`.
fn blade(s: &mut Stage, outer: [[f32; 2]; 2], inner: [[f32; 2]; 2], z: [f32; 2], thick: f32) {
    let white = s.paint(0xdfe1e0);
    let roof = s.tint(Surface::MetalPanel, 0x5a6066);
    let at = |p: [f32; 2], z: f32| Vec3::new(p[0], p[1], z);
    let top = [
        at(outer[0], z[0]),
        at(outer[1], z[0]),
        at(inner[1], z[1]),
        at(inner[0], z[1]),
    ];
    let low = top.map(|p| p - Vec3::Z * thick);
    s.b.quad(roof, top);
    s.b.quad(white, [low[1], low[0], low[3], low[2]]);
    for i in 0..4 {
        let k = (i + 1) % 4;
        s.b.quad(white, [low[i], low[k], top[k], top[i]]);
    }
}

pub fn convention_center(s: &mut Stage) {
    s.massing();
    blade(
        s,
        [[62.0, 158.0], [15.0, 214.0]],
        [[45.0, 136.0], [0.0, 176.0]],
        [35.0, 26.5],
        1.9,
    );
    blade(
        s,
        [[168.0, 81.0], [69.0, 152.0]],
        [[128.0, 54.0], [52.0, 130.0]],
        [33.0, 25.0],
        1.9,
    );
    let glass = Finish {
        pattern: Pattern::Curtain,
        surface: "MetalPanel".into(),
        color: "aab0b3".into(),
        frame: "c9cdce".into(),
        glass: "Shop".into(),
        bay: 3.0,
        story: 3.2,
        window: [3.0, 3.0],
        fin: [0.07, 0.1],
        ..Finish::default()
    };
    // Lobby glass between the old roof and the blades.
    let north = points(&[[42.0, 138.0], [56.0, 157.0], [18.0, 202.0], [6.0, 178.0]]);
    let south = points(&[[124.0, 57.0], [157.0, 80.0], [70.0, 142.0], [54.0, 128.0]]);
    s.volume(&glass, &north, [20.0, 29.0], RoofShape::Flat, 0.0);
    s.volume(&glass, &south, [20.0, 27.5], RoofShape::Flat, 0.0);
    // Entrance under a lower roof with a round hole of light.
    let f = Frame::wall(Vec3::new(112.0, 120.4, 0.0), Vec3::new(76.0, 146.3, 0.0));
    let white = s.paint(0xe4e6e5);
    s.b.bar(white, &f, -4.0, 40.0, 7.4, 8.6, -1.0, 11.0, 0);
    let lamp = s.p.lamp(crate::palette::Lamp::Ceiling);
    s.b.disc(
        lamp,
        f.at(30.0, 7.38, 6.5),
        -Vec3::Z,
        3.0,
        if s.near() { 24 } else { 8 },
    );
    if s.far() {
        return;
    }
    let steel = s.paint(0x3c4044);
    for u in [-2.0, 10.0, 22.0, 38.0] {
        s.b.tube(
            steel,
            f.at(u, 0.0, 9.6),
            f.at(u, 7.4, 9.6),
            0.35,
            0.35,
            10,
            false,
        );
    }
    sign(
        s,
        &f,
        [18.0, 8.9, 10.6],
        Font::Sans,
        1.3,
        0x5a6066,
        "COLORADO CONVENTION CENTER",
    );
    if s.near() {
        for u in [4.0, 18.0, 32.0] {
            s.lamp(f.at(u, 6.6, 6.0), rtd_render::kelvin(3800.0), 900.0, 26.0);
        }
    }
}

pub fn brown_palace(s: &mut Stage) {
    let wall = Finish {
        pattern: Pattern::Grid,
        bay: 3.3,
        story: 4.0,
        window: [1.45, 2.5],
        frame: "e4ddd0".into(),
        ..solid("Stone", "b0644a", "6d6660")
    };
    let ring = s.footprint(0);
    let base = Finish {
        pattern: Pattern::Curtain,
        surface: "Granite".into(),
        color: "8a4f40".into(),
        frame: "3a2a24".into(),
        glass: "Shop".into(),
        bay: 3.3,
        story: 5.4,
        window: [2.5, 3.9],
        ..Finish::default()
    };
    s.volume(&base, &ring, [0.0, 5.4], RoofShape::Flat, 0.0);
    s.volume(&wall, &ring, [5.4, 41.6], RoofShape::Flat, 0.0);
    s.parts(|p| p.bottom() > 40.0);
    let stone = s.tint(Surface::Stone, 0xa85d45);
    let dark = s.tint(Surface::Stone, 0x8c4a37);
    // String courses, and a cornice around the round corners.
    for (v0, v1, d) in [
        (5.2, 5.9, 0.4),
        (13.2, 13.7, 0.25),
        (25.4, 25.9, 0.25),
        (37.6, 38.1, 0.25),
    ] {
        s.b.band(dark, &inset(&ring, -d), v0, v1);
        s.b.floor(dark, &polygon(&inset(&ring, -d)), v1, true);
    }
    for (v0, v1, d) in [(41.0, 41.7, 0.35), (41.7, 42.4, 0.8), (42.4, 43.6, 1.15)] {
        let edge = inset(&ring, -d);
        s.b.slab(stone, &polygon(&edge), v0, v1);
    }
    for (f, w) in sides(&ring, 20.0) {
        if !s.far() {
            // Two floors under each arch.
            let n = (w / 6.6).round() as u32;
            for i in 0..n {
                let u = w * (i as f32 + 0.5) / n as f32;
                super::civic::arched_window(s, &f, dark, u, [26.4, 34.2], 4.6, 0.55, 3);
            }
        }
        if s.near() {
            facades::dentils(&mut s.b, &f, stone, [0.0, w], 40.4, [0.3, 0.5, 0.5]);
            for i in 0..4 {
                let u = w * (i as f32 + 0.5) / 4.0;
                s.floodlight(f.at(u, 6.4, 1.6), f.at(u, 30.0, 0.0), 1500.0);
            }
        }
    }
    // Gold letters over the corner on 17th Street and Broadway.
    for (f, w) in sides(&ring, 40.0) {
        for u in [7.0, w - 7.0] {
            sign(
                s,
                &f,
                [u, 5.32, 0.42],
                Font::Sans,
                0.5,
                0xe6c983,
                "The Brown Palace",
            );
        }
        if !s.far() {
            let green = rgb(0x1d4a38);
            facades::awning(
                &mut s.b,
                &f,
                [w * 0.5 - 4.0, w * 0.5 + 4.0],
                [3.2, 4.9],
                3.0,
                [green; 2],
            );
        }
    }
}

/// Business block from around 1900: shops on the street, string courses, and a
/// cornice that stands out by `eave`.  `top` is the height of the walls along
/// the street, and `arches` the height of the arched windows' sills.
pub fn business_block(
    s: &mut Stage,
    [base, trim]: [u32; 2],
    [top, eave]: [f32; 2],
    arches: Option<f32>,
) {
    s.parts(|_| true);
    let ring = s.footprint(0);
    let shops = Finish {
        pattern: Pattern::Curtain,
        surface: "Stone".into(),
        color: format!("{base:06x}"),
        frame: "2e2a26".into(),
        glass: "Shop".into(),
        bay: 3.6,
        story: 4.6,
        window: [2.8, 3.2],
        ..Finish::default()
    };
    s.volume(
        &shops,
        &inset(&ring, -0.12),
        [0.0, 4.6],
        RoofShape::Flat,
        0.0,
    );
    let stone = s.tint(Surface::Stone, trim);
    for (v0, v1, d) in [
        (4.6, 5.3, 0.45),
        (top - 5.4, top - 5.0, 0.3),
        (top - 1.3, top - 0.6, 0.45),
        (top - 0.6, top, eave),
        (top, top + 0.7, 0.35),
    ] {
        s.b.slab(stone, &polygon(&inset(&ring, -d)), v0, v1);
    }
    if s.far() {
        return;
    }
    for (f, w) in sides(&ring, 14.0) {
        if let Some(sill) = arches {
            let n = (w / 5.4).round() as u32;
            for i in 0..n {
                let u = w * (i as f32 + 0.5) / n as f32;
                let v = [sill, sill + 4.6];
                super::civic::arched_window(s, &f, stone, u, v, 3.4, 0.5, 3);
            }
        }
        if s.near() {
            let teeth = [0.35, 0.5, 0.45];
            facades::dentils(&mut s.b, &f, stone, [0.0, w], top - 1.8, teeth);
        }
    }
}

pub fn boulderado(s: &mut Stage) {
    let brick = Finish {
        pattern: Pattern::Grid,
        bay: 3.1,
        story: 3.9,
        window: [1.25, 2.1],
        frame: "3c4a3c".into(),
        ..solid("BrickRed", "d47a4c", "5c6158")
    };
    // The map's porch is narrower than the real one, so the front is drawn
    // straight here and the porch stands before the wall.
    let mut ring = s.footprint(0);
    if ring.len() == 16 {
        ring.drain(8..14);
    }
    s.volume(&brick, &ring, [0.0, 17.2], RoofShape::Flat, 0.0);
    let stone = s.tint(Surface::Stone, 0x8a5040);
    let green = s.tint(Surface::SidingPainted, 0x3e5a48);
    s.b.band(stone, &inset(&ring, -0.12), 4.1, 4.5);
    s.b.band(stone, &inset(&ring, -0.12), 0.0, 1.1);
    // Broad eaves on brackets.
    s.b.slab(green, &polygon(&inset(&ring, -1.1)), 17.1, 17.5);
    // The front faces 13th Street.
    let (from, to) = (Vec3::new(18.25, -16.48, 0.0), Vec3::new(10.97, 23.21, 0.0));
    let half = from.distance(to) / 2.0;
    let front = Frame::wall(from, to).moved(half, 0.0, 0.0);
    // Corner towers rise a story above the eaves.
    let roof = solid("RoofShingle", "4d6656", "4d6656");
    for (u, d) in [(-1.0f32, -4.4), (1.0, -4.4), (-1.0, -22.2), (1.0, -22.2)] {
        let u = u * (half - 4.0);
        let body = super::stage::plan(&front, [u - 4.0, u + 4.0], [d - 4.0, d + 4.46]);
        s.volume(&brick, &body, [17.0, 19.6], RoofShape::Flat, 0.0);
        let eave = super::stage::plan(&front, [u - 5.3, u + 5.3], [d - 5.3, d + 5.7]);
        s.volume(&roof, &eave, [19.6, 19.95], RoofShape::Hipped, 1.7);
        if s.near() && d > -5.0 {
            for i in 0..9 {
                let x = u - 4.8 + i as f32 * 1.2;
                s.b.bar(
                    green,
                    &front,
                    x - 0.07,
                    x + 0.07,
                    19.2,
                    19.6,
                    0.0,
                    1.2,
                    skip::TOP,
                );
            }
        }
    }
    // Porches of iron and wood between the towers, under a curved gable.
    let (a, z) = (-7.6, 7.6);
    let iron = s.paint(0x23282a);
    let n = 4;
    for i in 0..=n {
        let u = a + (z - a) * i as f32 / n as f32;
        s.b.bar(stone, &front, u - 0.28, u + 0.28, 0.0, 16.4, 1.2, 1.8, 0);
    }
    for v in [4.4, 8.3, 12.2, 16.2] {
        s.b.bar(
            stone,
            &front,
            a - 0.4,
            z + 0.4,
            v,
            v + 0.4,
            0.0,
            1.9,
            skip::BACK,
        );
        if v > 5.0 && v < 16.0 && !s.far() {
            s.b.bar(iron, &front, a, z, v + 1.35, v + 1.42, 1.72, 1.78, 0);
            if s.near() {
                let bars = ((z - a) / 0.16) as u32;
                for i in 0..bars {
                    let u = a + i as f32 * 0.16;
                    s.b.bar(
                        iron,
                        &front,
                        u,
                        u + 0.02,
                        v + 0.4,
                        v + 1.36,
                        1.74,
                        1.76,
                        skip::CAPS,
                    );
                }
            }
        }
    }
    let red = s.tint(Surface::BrickRed, 0xd47a4c);
    arched_panel(&mut s.b, red, &front, [0.0, 16.6], 4.4, 18.6, 1.6, 12);
    archivolt(
        &mut s.b,
        stone,
        &front,
        [0.0, 16.6],
        4.4,
        18.6,
        0.3,
        [0.4, 1.8],
        12,
    );
    if !s.far() {
        let back = front.moved(0.0, 0.0, 0.4).flipped();
        arched_panel(&mut s.b, red, &back, [0.0, 16.6], 4.4, 18.6, 0.0, 12);
        let cloth = rgb(0x1f5a45);
        facades::awning(&mut s.b, &front, [-6.2, 6.2], [2.9, 4.3], 4.6, [cloth; 2]);
        facades::awning(
            &mut s.b,
            &front,
            [-half + 0.6, -half + 7.6],
            [2.7, 4.2],
            1.8,
            [cloth; 2],
        );
        facades::awning(
            &mut s.b,
            &front,
            [half - 7.6, half - 0.6],
            [2.7, 4.2],
            1.8,
            [cloth; 2],
        );
        super::forms::colorado_flag(s, front.at(-3.4, 9.6, 2.2), 4.0);
        super::forms::us_flag(s, front.at(0.0, 9.6, 2.2), 4.0);
        sign(
            s,
            &front,
            [0.0, 3.02, 4.63],
            Font::Sans,
            0.3,
            0xf0ead8,
            "Hotel Boulderado",
        );
    }
    // The sign on the roof, in red neon to the south.
    let up = front.moved(0.0, 0.0, -8.0);
    neon::letters(
        s,
        &up,
        [0.0, 21.6, 0.0],
        Font::Sans,
        1.5,
        Some(Glow::Red),
        0xc03028,
        "HOTEL BOULDERADO",
    );
    if s.near() {
        s.lamp(
            front.at(0.0, 3.9, 3.0),
            rtd_render::kelvin(2800.0),
            420.0,
            16.0,
        );
    }
}
