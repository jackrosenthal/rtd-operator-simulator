//! RTD's shelters, ticket machines, and validators.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use crate::kit::{Builder, Color, Frame, Skin, WHITE, rgb, skip};
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};

const NAVY: Color = rgb(0x23408f);
const BRONZE: Color = rgb(0x33292a);
const BLACK: Color = rgb(0x17181a);
const GRAY: Color = rgb(0xb3b1aa);

/// Vending machine with "Tickets" above and "Welcome Aboard" below.
pub(super) fn ticket_machine(b: &mut Builder, p: &Palette, fine: bool) {
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let u = 0.47;
    let base = [-u + 0.02, u - 0.02];
    b.block(
        Surface::ConcreteWall,
        &f,
        base,
        [0.0, 0.24],
        [-0.3, 0.3],
        0.015,
    );
    b.bar(p.painted(GRAY), &f, -u, u, 0.24, 1.72, -0.34, 0.34, 0);
    b.bar(p.painted(NAVY), &f, -u, u, 1.72, 1.86, -0.34, 0.36, 0);
    b.bar(
        p.painted(NAVY),
        &f,
        -u - 0.02,
        u + 0.02,
        1.86,
        2.06,
        -0.36,
        0.4,
        0,
    );
    let g = f.moved(0.0, 0.0, 0.342);
    b.rect(p.sheeted(NAVY), &g, -u + 0.01, u - 0.01, 1.4, 1.7, 0.0);
    if !fine {
        b.rect(p.painted(BLACK), &g, -0.41, -0.06, 1.1, 1.36, 0.002);
        return;
    }
    let t = Text::new(Font::Black, 0.06, WHITE).oblique();
    p.label(b, &f.moved(0.03, 1.93, 0.402), "Tickets", &t);
    b.rect(p.sheeted(rgb(0xf1efe6)), &f, -0.24, 0.42, 1.74, 1.84, 0.362);
    let t = Text::new(Font::Sans, 0.05, BLACK).align(Align::Left);
    p.label_within(b, &f.moved(-0.22, 1.77, 0.364), "CASH & CARDS", &t, 0.6);
    let t = Text::new(Font::Sans, 0.05, WHITE)
        .align(Align::Right)
        .oblique();
    p.label(b, &g.moved(0.43, 1.585, 0.003), "Welcome Aboard", &t);
    p.logo(b, &g.moved(0.35, 1.455, 0.003), Logo::OlderWhite, 0.05);
    // RTD's mountains, and stripes that run to the logo.
    for (k, c) in [(0.0, 0xd8283c), (0.014, 0xef7d2a), (0.028, 0xf5c93a)] {
        b.rect(
            p.sheeted(rgb(c)),
            &g,
            -0.12,
            0.44,
            1.52 + k,
            1.53 + k,
            0.003,
        );
        let peaks = [
            (-0.4, 0.0),
            (-0.33, 0.07),
            (-0.28, 0.02),
            (-0.22, 0.09),
            (-0.12, 0.0),
        ];
        for w in peaks.windows(2) {
            let q = |(x, y): (f32, f32), lift: f32| g.at(x, 1.52 + k + y + lift, 0.003);
            b.quad(
                p.sheeted(rgb(c)),
                [q(w[0], 0.0), q(w[1], 0.0), q(w[1], 0.012), q(w[0], 0.012)],
            );
        }
    }
    // Screen, card reader, and keypad.
    b.bar(
        p.painted(rgb(0xd9d8d2)),
        &g,
        -0.43,
        -0.04,
        1.0,
        1.38,
        0.0,
        0.05,
        0,
    );
    b.rect(p.painted(BLACK), &g, -0.41, -0.06, 1.11, 1.36, 0.052);
    b.rect(p.lamp(Lamp::PanelBlue), &g, -0.39, -0.08, 1.13, 1.34, 0.054);
    let t = Text::new(Font::Sans, 0.022, WHITE)
        .align(Align::Left)
        .ink(Ink::Lit);
    for (i, s) in ["Purchase tickets", "Validate a ticket", "Stored value card"]
        .iter()
        .enumerate()
    {
        p.label_within(
            b,
            &g.moved(-0.37, 1.28 - i as f32 * 0.05, 0.056),
            s,
            &t,
            0.27,
        );
    }
    b.rect(p.sheeted(NAVY), &g, -0.41, -0.06, 1.02, 1.07, 0.052);
    let t = Text::new(Font::Sans, 0.017, WHITE);
    let at = g.moved(-0.235, 1.037, 0.054);
    p.label(b, &at, "PRESS 5 FOR AUDIO", &t.align(Align::Center));
    b.bar(p.painted(BLACK), &g, 0.0, 0.1, 1.24, 1.36, 0.0, 0.03, 0);
    b.bar(p.steel, &g, 0.0, 0.1, 1.08, 1.2, 0.0, 0.01, 0);
    for i in 0..12 {
        let (x, y) = (
            0.018 + (i % 3) as f32 * 0.024,
            1.175 - (i / 3) as f32 * 0.024,
        );
        b.rect(p.painted(BLACK), &g, x, x + 0.016, y, y + 0.016, 0.012);
    }
    b.rect(p.sheeted(rgb(0xf0a92c)), &g, 0.25, 0.44, 1.2, 1.3, 0.002);
    let t = Text::new(Font::Sans, 0.018, BLACK).align(Align::Center);
    p.label(b, &g.moved(0.345, 1.272, 0.004), "ATTENTION", &t);
    b.rect(p.sheeted(NAVY), &g, 0.25, 0.44, 1.31, 1.38, 0.002);
    b.rect(p.sheeted(NAVY), &g, 0.15, 0.21, 0.66, 1.36, 0.002);
    // Ticket tray and lock.
    b.bar(
        p.painted(rgb(0x8d8b85)),
        &g,
        -0.4,
        0.06,
        0.46,
        0.7,
        0.0,
        0.03,
        0,
    );
    b.rect(p.painted(BLACK), &g, -0.28, -0.06, 0.53, 0.63, 0.032);
    b.rect(
        p.painted(rgb(0x5d5b56)),
        &g,
        0.118,
        0.122,
        0.26,
        1.38,
        0.001,
    );
    b.sphere(p.painted(BLACK), g.at(0.4, 0.5, 0.02), 0.035, 8);
}

/// Card reader on a gray pedestal, beside a blue post with a round sign.
pub(super) fn validator(b: &mut Builder, p: &Palette, fine: bool) {
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let blue = rgb(0x1f56a8);
    b.bar(
        p.painted(rgb(0x8e8a80)),
        &f,
        -0.1,
        0.13,
        0.0,
        0.85,
        -0.09,
        0.09,
        0,
    );
    b.bar(
        p.painted(rgb(0xc9cbca)),
        &f,
        -0.1,
        0.13,
        0.85,
        1.28,
        -0.09,
        0.1,
        0,
    );
    b.bar(
        p.painted(blue),
        &f,
        -0.18,
        -0.11,
        0.0,
        2.2,
        -0.035,
        0.035,
        0,
    );
    let sides = if fine { 24 } else { 8 };
    for (n, d) in [(f.n, 0.045), (-f.n, -0.045)] {
        b.disc(p.sheeted(WHITE), f.at(-0.145, 2.3, d), n, 0.17, sides);
        b.disc(
            p.sheeted(rgb(0x1d4a7e)),
            f.at(-0.145, 2.3, d * 1.1),
            n,
            0.155,
            sides,
        );
    }
    if !fine {
        return;
    }
    let white = p.sheeted(WHITE);
    let red = p.sheeted(rgb(0xe0404a));
    let waves = |b: &mut Builder, f: &Frame, c: Vec3, k: f32| {
        for i in 1..4 {
            let r = k * 0.022 * i as f32;
            for j in 0..5 {
                let a = |j: i32| -0.75 + j as f32 * 0.3;
                let q = |a: f32, r: f32| c - f.r * a.cos() * r + f.up * a.sin() * r;
                let (a0, a1) = (a(j), a(j + 1));
                let w = k * 0.009;
                b.quad(red, [q(a1, r), q(a1, r + w), q(a0, r + w), q(a0, r)]);
            }
        }
    };
    for f in [f, f.moved(-0.29, 0.0, 0.0).flipped()] {
        waves(b, &f, f.at(-0.14, 2.3, 0.052), 1.2);
        // Hand with a card.
        b.rect(white, &f, -0.12, -0.06, 2.29, 2.33, 0.052);
        b.rect(white, &f, -0.09, -0.03, 2.24, 2.3, 0.053);
    }
    b.rect(
        p.sheeted(rgb(0x2362b5)),
        &f,
        -0.085,
        0.115,
        0.93,
        1.2,
        0.102,
    );
    b.rect(p.lamp(Lamp::PanelGreen), &f, -0.04, 0.07, 1.13, 1.18, 0.104);
    b.disc(white, f.at(0.015, 1.02, 0.103), f.n, 0.07, 20);
    b.disc(
        p.sheeted(rgb(0x1d4a7e)),
        f.at(0.015, 1.02, 0.104),
        f.n,
        0.063,
        20,
    );
    waves(b, &f, f.at(0.025, 1.02, 0.106), 0.5);
    b.rect(p.sheeted(rgb(0x1b2c5a)), &f, -0.09, 0.12, 0.78, 0.86, 0.092);
    let t = Text::new(Font::Sans, 0.026, WHITE);
    p.label(b, &f.moved(0.02, 0.79, 0.094), "V1012", &t);
    // Fare notice on the post.
    b.bar(p.painted(blue), &f, -0.2, 0.1, 1.42, 1.9, 0.036, 0.05, 0);
    b.rect(
        p.sheeted(rgb(0xf3f1ea)),
        &f,
        -0.185,
        0.085,
        1.45,
        1.8,
        0.052,
    );
    for i in 0..9 {
        let v = 1.75 - i as f32 * 0.03;
        let w = [0.2, 0.17, 0.22][i % 3];
        b.rect(
            p.sheeted(rgb(0x8a93a3)),
            &f,
            -0.17,
            -0.17 + w,
            v,
            v + 0.008,
            0.053,
        );
    }
}

/// Advertisements for businesses that do not exist: background, accent, and
/// lines.
const ADS: [(u32, u32, [&str; 3]); 4] = [
    (
        0xf1ede2,
        0xc3202c,
        ["PIKA", "MATTRESS", "Sleep a mile higher"],
    ),
    (
        0x123f5c,
        0xf0b335,
        ["COLUMBINE", "CREDIT UNION", "Bank where you live"],
    ),
    (
        0x2f5d3a,
        0xf6efd9,
        ["HIGH PRAIRIE", "GROCERS", "Peaches are in"],
    ),
    (
        0x3b2350,
        0xff9d5c,
        ["ALPENGLOW", "DENTAL", "New smiles daily"],
    ),
];

/// Poster, `w` by `h` meters, lit from behind, on the frame's origin.
fn poster(b: &mut Builder, p: &Palette, f: &Frame, [w, h]: [f32; 2], ad: usize, fine: bool) {
    let (ground, accent, [a, c, line]) = ADS[ad % ADS.len()];
    let u = w / 2.0;
    b.rect(p.sheeted(rgb(ground)), f, -u, u, 0.0, h, 0.0);
    if !fine {
        return;
    }
    let e = 0.003;
    b.rect(p.sheeted(rgb(accent)), f, -u, u, 0.0, h * 0.16, e);
    b.disc(
        p.sheeted(rgb(accent)),
        f.at(0.0, h * 0.43, e),
        f.n,
        w * 0.33,
        32,
    );
    b.disc(
        p.sheeted(rgb(ground)),
        f.at(w * 0.06, h * 0.46, 2.0 * e),
        f.n,
        w * 0.22,
        32,
    );
    let t = Text::new(Font::Sans, 0.17, rgb(accent)).align(Align::Center);
    p.label_within(b, &f.moved(0.0, h * 0.84, e), a, &t, w * 0.88);
    p.label_within(b, &f.moved(0.0, h * 0.72, e), c, &t, w * 0.88);
    let t = Text::new(Font::Sans, 0.075, rgb(ground)).align(Align::Center);
    p.label_within(b, &f.moved(0.0, h * 0.06, 2.0 * e), line, &t, w * 0.9);
}

/// Bench with a back, along the frame's right axis.
pub(super) fn seat(b: &mut Builder, s: Skin, f: &Frame, half: f32, back: bool) {
    for i in 0..4 {
        let d = 0.02 + i as f32 * 0.1;
        b.bar(s, f, -half, half, 0.43, 0.46, d, d + 0.07, 0);
    }
    if back {
        for v in [0.6, 0.72, 0.84] {
            b.bar(s, f, -half, half, v, v + 0.07, -0.03, 0.0, 0);
        }
    }
    for u in [-half + 0.15, half - 0.15] {
        b.bar(s, f, u - 0.02, u + 0.02, 0.0, 0.43, 0.15, 0.25, skip::CAPS);
    }
}

/// Dark bronze shelter under an arched roof.  With `ad`, a poster closes the
/// downstream end.
pub(super) fn vault(b: &mut Builder, p: &Palette, ad: Option<u8>, fine: bool) {
    let f = Frame::facing(Vec3::new(-0.75, 0.0, 0.0), 0.0);
    let frame = p.painted(BRONZE);
    let (half, deep) = (1.85, 1.35);
    for u in [-half, half] {
        for d in [0.0, deep] {
            b.bar(
                frame,
                &f,
                u - 0.05,
                u + 0.05,
                0.0,
                2.3,
                d - 0.05,
                d + 0.05,
                skip::CAPS,
            );
            if fine {
                b.tube(
                    frame,
                    f.at(u, 0.0, d),
                    f.at(u, 0.03, d),
                    0.12,
                    0.12,
                    12,
                    true,
                );
            }
        }
    }
    // Eaves, and the vault from front to back.
    let (lo, hi) = (-0.2, deep + 0.25);
    let e = half + 0.2;
    for d in [lo, hi - 0.08] {
        b.bar(frame, &f, -e, e, 2.28, 2.42, d, d + 0.08, 0);
    }
    for u in [-e, e - 0.08] {
        b.bar(frame, &f, u, u + 0.08, 2.28, 2.42, lo, hi, 0);
    }
    let n = if fine { 12 } else { 4 };
    let mid = (lo + hi) / 2.0;
    let r = (hi - lo) / 2.0;
    let at = |u: f32, i: usize, k: f32| {
        let t = 1.0 - 2.0 * i as f32 / n as f32;
        f.at(u, 2.42 + 0.36 * (1.0 - t * t) * k, mid + r * t)
    };
    for i in 0..n {
        let q = [
            at(-e, i, 1.0),
            at(e, i, 1.0),
            at(e, i + 1, 1.0),
            at(-e, i + 1, 1.0),
        ];
        b.quad(frame, q);
        b.quad(
            p.painted(rgb(0x6d625c)),
            [q[1], q[0], q[3], q[2]].map(|v| v - f.up * 0.03),
        );
        for u in [-e + 0.03, e - 0.03] {
            let g = [
                at(u, i, 0.0),
                at(u, i + 1, 0.0),
                at(u, i + 1, 1.0),
                at(u, i, 1.0),
            ];
            b.quad(p.painted(rgb(0x4b3f3c)), g);
            b.quad(p.painted(rgb(0x4b3f3c)), [g[1], g[0], g[3], g[2]]);
        }
    }
    if fine {
        for s in [-1.0f32, 1.0] {
            let c = f.at(s * e, 2.6, mid);
            b.disc(frame, c, f.r * s, 0.13, 20);
            b.disc(
                p.painted(rgb(0x6d625c)),
                c + f.r * s * 0.004,
                f.r * s,
                0.1,
                20,
            );
        }
    }
    // Glass behind and at one end.
    for i in 0..3 {
        let u = -half + 0.05 + i as f32 * (2.0 * half - 0.1) / 3.0;
        let w = (2.0 * half - 0.1) / 3.0;
        b.rect(p.clear, &f, u, u + w, 0.3, 2.15, 0.0);
        b.bar(
            frame,
            &f,
            u + w - 0.02,
            u + w + 0.02,
            0.0,
            2.28,
            -0.02,
            0.02,
            skip::CAPS,
        );
    }
    for v in [0.28, 2.15] {
        b.bar(frame, &f, -half, half, v - 0.025, v + 0.025, -0.02, 0.02, 0);
    }
    let end = Frame {
        o: f.at(half, 0.0, deep / 2.0),
        r: -f.n,
        up: f.up,
        n: f.r,
    };
    match ad {
        Some(ad) => {
            b.bar(frame, &end, -0.66, 0.66, 0.3, 2.2, -0.09, 0.09, 0);
            poster(
                b,
                p,
                &end.moved(0.0, 0.38, 0.095),
                [1.18, 1.73],
                ad as usize,
                fine,
            );
            let back = end.flipped().moved(0.0, 0.38, 0.095);
            poster(b, p, &back, [1.18, 1.73], ad as usize + 1, fine);
        }
        None => b.rect(p.clear, &end, -0.6, 0.6, 0.3, 2.15, 0.0),
    }
    let far = end.moved(0.0, 0.0, -2.0 * half);
    b.rect(p.clear, &far, -0.6, -0.05, 0.3, 2.15, 0.0);
    b.bar(
        frame,
        &far,
        -0.07,
        -0.03,
        0.0,
        2.28,
        -0.02,
        0.02,
        skip::CAPS,
    );
    let place = f.moved(-0.35, 0.0, 0.12);
    seat(b, frame, &place, 1.15, true);
    b.rect(
        p.lamp(Lamp::Ceiling),
        &f.shelf(0.0, 2.44, mid),
        -0.6,
        0.6,
        -0.05,
        0.05,
        0.0,
    );
    if fine {
        // Timetable case.
        let g = f.moved(half - 0.55, 1.1, 0.03);
        b.bar(frame, &g, -0.3, 0.3, 0.0, 0.85, 0.0, 0.03, 0);
        b.rect(p.sheeted(rgb(0xf3f2ec)), &g, -0.27, 0.27, 0.03, 0.82, 0.032);
        p.logo(b, &g.moved(0.16, 0.74, 0.034), Logo::Red, 0.05);
        for i in 0..14 {
            let v = 0.66 - i as f32 * 0.043;
            b.rect(
                p.sheeted(rgb(0x9aa1ab)),
                &g,
                -0.24,
                0.24,
                v,
                v + 0.012,
                0.034,
            );
        }
    }
}

/// Boulder's blue shelter with a roof that curves up toward the street.
pub(super) fn blue(b: &mut Builder, p: &Palette, fine: bool) {
    let f = Frame::facing(Vec3::new(-0.7, 0.0, 0.0), 0.0);
    let frame = p.painted(rgb(0x1d4f86));
    let half = 2.0;
    for u in [-half + 0.25, half - 0.25] {
        b.tube(
            frame,
            f.at(u, 0.0, 0.0),
            f.at(u, 2.35, 0.0),
            0.05,
            0.05,
            10,
            false,
        );
        let arm = [
            f.at(u, 2.1, 0.0),
            f.at(u, 2.42, 0.35),
            f.at(u, 2.62, 0.9),
            f.at(u, 2.72, 1.6),
        ];
        b.pipe(frame, &arm, 0.045, if fine { 8 } else { 4 });
    }
    let n = if fine { 10 } else { 3 };
    let at = |u: f32, i: usize| {
        let t = i as f32 / n as f32;
        f.at(u, 2.36 + 0.42 * (t * PI / 2.0).sin(), -0.35 + 2.1 * t)
    };
    for i in 0..n {
        let q = [at(-half, i + 1), at(half, i + 1), at(half, i), at(-half, i)];
        b.quad(frame, q.map(|v| v + f.up * 0.04));
        b.quad(
            Skin::new(Surface::MetalCorrugated.into(), rgb(0xdfe3e6)),
            [q[1], q[0], q[3], q[2]],
        );
    }
    for i in 0..2 {
        let u = -half + 0.3 + i as f32 * (half - 0.3);
        b.rect(p.clear, &f, u, u + half - 0.34, 0.25, 2.1, 0.0);
    }
    for v in [0.25, 2.1] {
        b.bar(
            frame,
            &f,
            -half + 0.25,
            half - 0.25,
            v - 0.025,
            v + 0.025,
            -0.02,
            0.02,
            0,
        );
    }
    b.bar(frame, &f, -0.025, 0.025, 0.0, 2.1, -0.02, 0.02, skip::CAPS);
    seat(b, p.painted(BLACK), &f.moved(-0.4, 0.0, 0.1), 1.0, true);
    b.rect(
        p.lamp(Lamp::Ceiling),
        &f.shelf(0.0, 2.6, 0.75),
        -0.6,
        0.6,
        -0.04,
        0.04,
        0.0,
    );
    let g = f.moved(half - 0.9, 1.1, 0.03);
    b.rect(p.sheeted(rgb(0xf3f2ec)), &g, -0.27, 0.27, 0.0, 0.8, 0.0);
    if fine {
        p.logo(b, &g.moved(0.14, 0.7, 0.002), Logo::Red, 0.05);
        b.rect(p.sheeted(rgb(0x2b6fae)), &g, -0.25, 0.25, 0.05, 0.6, 0.002);
    }
}

/// Stainless and glass box with a flat roof, for downtown streets.
pub(super) fn glass(b: &mut Builder, p: &Palette, ad: u8, fine: bool) {
    let f = Frame::facing(Vec3::new(-0.7, 0.0, 0.0), 0.0);
    let frame = p.painted(rgb(0x34383b));
    let half = 2.1;
    for u in [-half, 0.0, half] {
        b.bar(
            frame,
            &f,
            u - 0.04,
            u + 0.04,
            0.0,
            2.45,
            -0.04,
            0.04,
            skip::CAPS,
        );
        b.bar(frame, &f, u - 0.03, u + 0.03, 2.38, 2.46, -0.1, 1.45, 0);
    }
    b.bar(
        frame,
        &f,
        -half - 0.1,
        half + 0.1,
        2.46,
        2.56,
        -0.15,
        1.5,
        0,
    );
    for s in [0.0, 1.0] {
        let u = -half + s * half;
        b.rect(p.clear, &f, u + 0.05, u + half - 0.05, 0.2, 2.3, 0.0);
    }
    let end = Frame {
        o: f.at(half, 0.0, 0.62),
        r: -f.n,
        up: f.up,
        n: f.r,
    };
    b.bar(frame, &end, -0.64, 0.64, 0.12, 2.25, -0.09, 0.09, 0);
    poster(
        b,
        p,
        &end.moved(0.0, 0.4, 0.095),
        [1.16, 1.75],
        ad as usize,
        fine,
    );
    poster(
        b,
        p,
        &end.flipped().moved(0.0, 0.4, 0.095),
        [1.16, 1.75],
        ad as usize + 2,
        fine,
    );
    seat(b, Skin::from(p.steel), &f.moved(-0.5, 0.0, 0.1), 1.0, false);
    b.rect(
        p.lamp(Lamp::Ceiling),
        &f.shelf(0.0, 2.45, 0.7),
        -1.2,
        1.2,
        -0.05,
        0.05,
        0.0,
    );
}

/// West Colfax's orange shelter between curved steel ribs.
pub(super) fn orange(b: &mut Builder, p: &Palette, fine: bool) {
    let f = Frame::facing(Vec3::new(-0.75, 0.0, 0.0), 0.0);
    let paint = p.painted(rgb(0xdc6a1c));
    let amber = Skin::new(p.frosted, rgb(0xe8903a));
    let half = 1.8;
    b.bar(paint, &f, -half, half, 2.25, 2.5, -0.1, 1.5, 0);
    for d in [0.0, 1.4] {
        for u in [-half + 0.06, half - 0.06] {
            b.bar(
                paint,
                &f,
                u - 0.05,
                u + 0.05,
                0.0,
                2.25,
                d - 0.05,
                d + 0.05,
                skip::CAPS,
            );
        }
    }
    b.bar(paint, &f, -half, half, 0.12, 0.62, -0.03, 0.03, 0);
    b.rect(amber, &f, -half + 0.1, half - 0.1, 0.62, 2.2, 0.0);
    for v in [1.15, 1.7] {
        b.bar(paint, &f, -half, half, v - 0.03, v + 0.03, -0.03, 0.03, 0);
    }
    for s in [-1.0f32, 1.0] {
        let end = Frame {
            o: f.at(half * s, 0.0, 0.7),
            r: -f.n * s,
            up: f.up,
            n: f.r * s,
        };
        b.rect(amber, &end, -0.62, 0.1, 0.62, 2.2, -0.05);
        b.bar(paint, &end, -0.62, 0.1, 0.12, 0.62, -0.08, -0.02, 0);
        // Rib that bows outward.
        let n = if fine { 10 } else { 4 };
        for d in [-0.78, 0.78] {
            let at = |i: usize, w: f32| {
                let t = i as f32 / n as f32;
                end.at(d + w, 2.62 * t, 0.02 + 0.24 * (t * PI).sin())
            };
            for i in 0..n {
                let q = [at(i, -0.13), at(i, 0.13), at(i + 1, 0.13), at(i + 1, -0.13)];
                b.quad(p.steel, q);
                b.quad(p.steel, [q[1], q[0], q[3], q[2]]);
            }
        }
    }
    seat(b, paint, &f.moved(0.0, 0.0, 0.1), 1.2, false);
    b.rect(
        p.lamp(Lamp::Ceiling),
        &f.shelf(0.0, 2.24, 0.7),
        -0.6,
        0.6,
        -0.05,
        0.05,
        0.0,
    );
}

/// Shelter of the old 15L stations, 9 m long.  The pylon stands at the end
/// that approaching drivers see first.
pub(super) fn long(b: &mut Builder, p: &Palette, ad: u8, fine: bool) {
    let f = Frame::facing(Vec3::new(-0.8, 0.0, 0.0), 0.0);
    let steel = p.painted(rgb(0xb9bdc0));
    let gray = p.painted(rgb(0x7d8488));
    let glass = Skin::new(p.frosted, rgb(0xe6eef0));
    let half = 4.4;
    // The roof rises toward the curb.
    let (back, front) = (Vec2::new(-0.25, 2.65), Vec2::new(1.75, 3.25));
    let roof = |u: f32, t: f32, lift: f32| {
        let q = back.lerp(front, t);
        f.at(u, q.y + lift, q.x)
    };
    for q in [
        [(-half, 0.0), (half, 0.0), (half, 1.0), (-half, 1.0)],
        [(half, 0.0), (-half, 0.0), (-half, 1.0), (half, 1.0)],
    ] {
        b.quad(glass, q.map(|(u, t)| roof(u, t, 0.06)));
    }
    let bays = 4;
    for i in 0..=bays {
        let u = -half + 2.0 * half * i as f32 / bays as f32;
        let u = u.clamp(-half + 0.05, half - 0.05);
        for (d, top) in [(0.0, 2.7), (1.15, 3.05)] {
            let deep = d - 0.05;
            b.bar(
                steel,
                &f,
                u - 0.05,
                u + 0.05,
                0.0,
                top,
                deep,
                d + 0.05,
                skip::CAPS,
            );
        }
        b.tube(
            steel,
            roof(u, 0.0, 0.0),
            roof(u, 1.0, 0.0),
            0.05,
            0.05,
            4,
            true,
        );
    }
    if fine {
        for t in [0.0, 0.33, 0.67, 1.0] {
            b.tube(
                steel,
                roof(-half, t, 0.02),
                roof(half, t, 0.02),
                0.03,
                0.03,
                4,
                true,
            );
        }
    }
    // Glass behind the benches, with a band of dots.
    for i in [0, 1, 3] {
        let u = -half + 2.0 * half * i as f32 / bays as f32;
        let (a, z) = (u + 0.12, u + 2.0 * half / bays as f32 - 0.12);
        b.rect(p.clear, &f, a, z, 0.2, 2.35, 0.0);
        for v in [0.2, 2.35] {
            b.bar(steel, &f, a, z, v - 0.03, v + 0.03, -0.03, 0.03, 0);
        }
        b.rect(glass, &f, a, z, 1.0, 1.7, 0.012);
        b.rect(glass, &f.flipped(), -z, -a, 1.0, 1.7, 0.012);
    }
    let bench = p.painted(rgb(0x5a2620));
    for u in [-2.6, 2.6] {
        seat(b, bench, &f.moved(u, 0.0, 0.12), 0.85, true);
    }
    let end = Frame {
        o: f.at(-half - 0.32, 0.0, 0.75),
        r: f.n,
        up: f.up,
        n: -f.r,
    };
    b.bar(gray, &end, -0.68, 0.68, 0.12, 2.3, -0.2, 0.2, 0);
    b.bar(
        p.painted(rgb(0x1467b8)),
        &end,
        -0.68,
        0.68,
        2.3,
        3.7,
        -0.2,
        0.2,
        0,
    );
    for (g, k) in [(end, 0), (end.flipped(), 1)] {
        poster(
            b,
            p,
            &g.moved(0.0, 0.42, 0.205),
            [1.0, 1.6],
            (ad + k) as usize,
            fine,
        );
    }
    for u in [-1.4, 1.4] {
        b.rect(
            p.lamp(Lamp::Ceiling),
            &f.shelf(u, 2.72, 0.5),
            -0.6,
            0.6,
            -0.05,
            0.05,
            0.0,
        );
    }
}

/// Red frame under a frosted barrel roof, with glass behind and at one end.
pub(super) fn red(b: &mut Builder, p: &Palette, fine: bool) {
    let f = Frame::facing(Vec3::new(-0.75, 0.0, 0.0), 0.0);
    let paint = p.painted(rgb(0x96252c));
    let (half, deep) = (1.95f32, 1.5f32);
    let post = |b: &mut Builder, u: f32, d: f32| {
        let ([u0, u1], [d0, d1]) = ([u - 0.045, u + 0.045], [d - 0.045, d + 0.045]);
        b.bar(paint, &f, u0, u1, 0.0, 2.45, d0, d1, skip::CAPS);
        if fine {
            let [u0, u1, d0, d1] = [u0 - 0.06, u1 + 0.06, d0 - 0.06, d1 + 0.06];
            b.bar(paint, &f, u0, u1, 0.0, 0.05, d0, d1, skip::BOTTOM);
        }
    };
    for u in [-half, half] {
        for d in [0.0, deep] {
            post(b, u, d);
        }
    }
    post(b, 0.0, 0.0);

    // The roof reaches past the posts, and curves from front to back.
    let (lo, hi, end) = (-0.25, deep + 0.45, half + 0.3);
    let n = if fine { 10 } else { 4 };
    let at = |u: f32, i: usize, lift: f32| {
        let t = i as f32 / n as f32;
        let rise = 0.34 * (1.0 - (2.0 * t - 1.0).powi(2));
        f.at(u, 2.45 + rise + lift, hi + (lo - hi) * t)
    };
    let roof = Skin::new(p.frosted, rgb(0xdfe6e4));
    let ribs = [-end, -half, 0.0, half, end - 0.06];
    for i in 0..n {
        let j = i + 1;
        b.quad(
            roof,
            [
                at(-end, i, 0.07),
                at(end, i, 0.07),
                at(end, j, 0.07),
                at(-end, j, 0.07),
            ],
        );
        for u in ribs {
            let v = u + 0.06;
            b.quad(
                paint,
                [
                    at(u, i, 0.08),
                    at(v, i, 0.08),
                    at(v, j, 0.08),
                    at(u, j, 0.08),
                ],
            );
            b.quad(
                paint,
                [at(v, i, 0.0), at(u, i, 0.0), at(u, j, 0.0), at(v, j, 0.0)],
            );
            b.quad(
                paint,
                [at(u, i, 0.0), at(u, i, 0.08), at(u, j, 0.08), at(u, j, 0.0)],
            );
            b.quad(
                paint,
                [at(v, i, 0.08), at(v, i, 0.0), at(v, j, 0.0), at(v, j, 0.08)],
            );
        }
    }
    for d in [lo, hi - 0.06] {
        b.bar(paint, &f, -end, end, 2.43, 2.54, d, d + 0.06, 0);
    }

    let end = Frame {
        o: f.at(half, 0.0, deep / 2.0),
        r: -f.n,
        up: f.up,
        n: f.r,
    };
    for (g, w) in [(f, half), (end, deep / 2.0)] {
        b.rect(p.clear, &g, -w, w, 0.38, 2.2, 0.0);
        for v in [0.35, 2.2] {
            b.bar(paint, &g, -w, w, v - 0.03, v + 0.03, -0.025, 0.025, 0);
        }
    }
    seat(b, paint, &f.moved(0.0, 0.0, 0.12), 1.2, false);
    if fine {
        for u in [-0.6, 0.0, 0.6] {
            b.bar(paint, &f, u - 0.02, u + 0.02, 0.46, 0.62, 0.14, 0.5, 0);
        }
        for u in [-1.0, 1.0] {
            b.bar(paint, &f, u - 0.03, u + 0.03, 0.0, 0.43, 0.28, 0.34, 0);
        }
    }
}

/// Canopy of the US 36 stations: maroon fins that hold a cantilevered roof.
/// The front of the roof is over the origin.
pub(super) fn maroon(b: &mut Builder, p: &Palette, bays: u8, fine: bool) {
    let paint = p.painted(rgb(0x7c2430));
    let gray = p.painted(rgb(0x8c999b));
    let roof = Skin::new(p.frosted, rgb(0xe9eeec));
    /// Meters to which the masts rise.
    const TOP: f32 = 5.3;
    /// Meters from the last mast to the end of the roof.
    const EAVE: f32 = 1.22;
    let (bay, back, front) = (3.05f32, -2.7f32, 0.6f32);
    let half = bay * f32::from(bays) / 2.0;
    let f = Frame::facing(Vec3::ZERO, 0.0);
    // The roof bows upward toward the front.
    let height = |t: f32| 3.0 + 0.6 * (t * PI / 2.0).sin();
    let steps = if fine { 7 } else { 2 };
    for i in 0..=bays {
        let u = bay * f32::from(i) - half;
        let (across, deep) = ([u - 0.32, u + 0.32], [back - 0.4, back + 0.4]);
        b.block(Surface::ConcreteWall, &f, across, [0.0, 0.75], deep, 0.03);
        // Two flanges and a web, which taper toward the top.
        for (d, lean) in [(back - 0.24, 0.1), (back + 0.24, -0.1)] {
            let q = |v: f32, e: f32, w: f32| f.at(u + w, v, d + lean * (v - 0.75) / 4.6 + e);
            for (e, w0, w1) in [(-0.02, 0.13, -0.13), (0.02, -0.13, 0.13)] {
                b.quad(
                    paint,
                    [q(0.75, e, w0), q(0.75, e, w1), q(TOP, e, w1), q(TOP, e, w0)],
                );
            }
        }
        b.bar(
            paint,
            &f,
            u - 0.02,
            u + 0.02,
            0.75,
            TOP,
            back - 0.15,
            back + 0.15,
            0,
        );
        // Rib under the roof, deep at the fin.
        for k in 0..steps {
            let at = |k: usize, drop: f32, w: f32| {
                let t = k as f32 / steps as f32;
                let deep = 0.42 - 0.27 * t;
                f.at(
                    u + w,
                    height(t) - 0.05 - deep * drop,
                    back + (front - back) * t,
                )
            };
            for w in [-0.07, 0.07] {
                let q = [
                    at(k, 1.0, w),
                    at(k + 1, 1.0, w),
                    at(k + 1, 0.0, w),
                    at(k, 0.0, w),
                ];
                b.quad(paint, if w < 0.0 { q } else { [q[1], q[0], q[3], q[2]] });
            }
            let q = [
                at(k, 1.0, -0.07),
                at(k, 1.0, 0.07),
                at(k + 1, 1.0, 0.07),
                at(k + 1, 1.0, -0.07),
            ];
            b.quad(paint, q);
        }
        if fine {
            // Tie from the fin's top to the middle of the rib.
            let hold = f.at(u, height(0.72), back + (front - back) * 0.72);
            b.tube(
                p.steel,
                f.at(u, TOP - 0.2, back),
                hold,
                0.014,
                0.014,
                4,
                false,
            );
        }
    }
    let rows = if fine { 7 } else { 2 };
    for k in 0..rows {
        let at = |k: usize, u: f32, lift: f32| {
            let t = k as f32 / rows as f32;
            f.at(u, height(t) + lift, back + (front - back) * t)
        };
        let (l, r) = (-half - EAVE, half + EAVE);
        let q = [
            at(k + 1, l, 0.05),
            at(k + 1, r, 0.05),
            at(k, r, 0.05),
            at(k, l, 0.05),
        ];
        b.quad(roof, q);
        b.quad(roof, [q[1], q[0], q[3], q[2]]);
        b.tube(paint, at(k, l, 0.0), at(k, r, 0.0), 0.045, 0.045, 4, true);
    }
    let edge = f.at(0.0, height(1.0), front);
    b.cuboid(
        paint,
        edge - Vec3::new(0.05, half + EAVE, 0.08),
        edge + Vec3::new(0.05, half + EAVE, 0.07),
    );
    // Beam between the fins.
    b.bar(paint, &f, -half, half, 2.45, 2.8, back - 0.1, back + 0.1, 0);
    // Windscreens in gray frames, and benches between.
    for i in 0..bays {
        let u = bay * f32::from(i) - half;
        let (u0, u1) = (u + 0.4, u + bay - 0.4);
        let d = back + 0.5;
        b.rect(p.clear, &f, u0, u1, 0.25, 2.3, d);
        for v in [0.2, 1.2, 2.3] {
            b.bar(gray, &f, u0, u1, v, v + 0.06, d - 0.03, d + 0.03, 0);
        }
        for u in [u0, u1 - 0.06] {
            b.bar(gray, &f, u, u + 0.06, 0.0, 2.36, d - 0.03, d + 0.03, 0);
        }
        if i % 2 == 0 {
            seat(
                b,
                p.painted(rgb(0x2b2f31)),
                &f.moved((u0 + u1) / 2.0, 0.0, d + 0.25),
                0.95,
                true,
            );
        }
        let lamp = crate::facades::shelf_down(&f, 0.0, height(0.4) - 0.1);
        let u = (u0 + u1) / 2.0;
        b.rect(
            p.lamp(Lamp::Ceiling),
            &lamp,
            u - 0.6,
            u + 0.6,
            -1.9,
            -1.8,
            0.0,
        );
    }
}
