//! Steel coasters.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use super::track::{beside, chunks, clears, nearest, path, seats, steps};
use super::{BOTH, Park, SUMMER, beacon, strut};
use crate::kit::Skin;
use crate::landmarks::forms::lattice;
use crate::landmarks::show::{self, Leg, Motion, Path, Timetable, circle};
use crate::landmarks::{Glow, Stage};

/// Cross section of a track, and what holds the track up.
struct Style {
    rail: u32,
    legs: u32,
    /// Half of the gauge.
    gauge: f32,
    /// The spine's place, toward the riders' heads, and radius.
    spine: [f32; 2],
    /// Trains need this space below and above the track.
    room: [f32; 2],
    /// Meters between columns.
    bay: f32,
    /// Radius of the columns.
    leg: f32,
}

fn rails(s: &mut Stage, path: &Path, range: [f32; 2], style: &Style) {
    let color = s.paint(style.rail);
    let [rise, r] = style.spine;
    if s.far() {
        let line = beside(path, range, 4.0, 0.0, rise * 0.5);
        s.b.pipe(color, &line, 0.38, 3);
        return;
    }
    let (step, sides, k) = if s.near() {
        (1.0, 5, 1.0)
    } else {
        (2.5, 3, 1.5)
    };
    let spine = beside(path, range, step, 0.0, rise);
    s.b.pipe(color, &spine, r, sides + 2);
    for side in [-style.gauge, style.gauge] {
        let rail = beside(path, range, step, side, 0.0);
        s.b.pipe(color, &rail, 0.065 * k, sides);
    }
    for u in steps(range, if s.near() { 1.1 } else { 2.6 }) {
        let (p, dir, up) = path.frame(u);
        let across = dir.cross(up) * style.gauge;
        let hub = p + up * rise * 0.8;
        for end in [p - across, p + across] {
            strut(s, color, hub, end, 0.05 * k);
        }
    }
}

/// Columns under a track, or beside a track whose riders hang below.  Each
/// stands where trains elsewhere pass free.
fn columns(s: &mut Stage, path: &Path, range: [f32; 2], style: &Style) {
    let color = s.paint(style.legs);
    let k = if s.far() { 1.3 } else { 1.0 };
    let hangs = style.spine[0] > 0.0;
    let sides = if s.near() { 9 } else { 4 };
    for u in steps(range, style.bay).skip(1) {
        let (p, dir, up) = path.frame(u);
        let g = s.ground(p.truncate());
        let h = p.z - g;
        if up.z < 0.25 || h < 1.2 {
            continue;
        }
        let right = dir.cross(Vec3::Z).normalize_or(Vec3::X);
        let r = style.leg * (0.75 + h / 60.0) * k;
        let foot = |head: Vec3, lean: Vec3| (head + lean * (head.z - g)).with_z(g - 0.6);
        if hangs {
            // The arm reaches over the riders' feet to a column beside.
            let head = p + up * (style.spine[0] + 0.3);
            for side in [2.3, -2.3, 3.4, -3.4] {
                let knee = head + right * side + Vec3::Z * 0.5;
                let base = foot(knee, right * side.signum() * 0.06);
                if !clears(path, u, [knee, base], style.room, 1.9) {
                    continue;
                }
                s.b.tube(color, base, knee, r, r * 0.9, sides, false);
                s.b.tube(color, knee, head, r * 0.8, r * 0.7, sides, true);
                if h > 11.0 {
                    let brace = foot(knee, right * side.signum() * 0.3);
                    if clears(path, u, [knee, brace], style.room, 1.9) {
                        s.b.tube(color, brace, knee, r * 0.8, r * 0.7, sides, false);
                    }
                }
                break;
            }
            continue;
        }
        let head = p + up * (style.spine[0] - 0.1);
        let leans: &[[f32; 2]] = if h > 9.0 {
            &[[-0.2, 0.2], [-0.3, 0.1], [-0.1, 0.3]]
        } else {
            &[[0.0, 0.0], [0.25, 0.25], [-0.25, -0.25]]
        };
        for pair in leans {
            let feet = pair.map(|l| foot(head, right * l));
            if feet
                .iter()
                .all(|&f| clears(path, u, [head, f], style.room, 1.7))
            {
                for f in &feet[..if pair[0] == pair[1] { 1 } else { 2 }] {
                    s.b.tube(color, *f, head, r, r * 0.8, sides, false);
                }
                break;
            }
        }
    }
}

fn coaster(park: &mut Park, line: &Path, style: &Style) {
    for range in chunks(line, 70.0) {
        park.piece([110.0, 380.0], |s| {
            rails(s, line, range, style);
            columns(s, line, range, style);
        });
    }
}

pub fn mind_eraser(park: &mut Park) {
    let line = path(park, "mind-eraser");
    let style = Style {
        rail: 0xb3252f,
        legs: 0x2f9da0,
        gauge: 0.6,
        spine: [0.75, 0.24],
        room: [-4.2, 1.4],
        bay: 8.5,
        leg: 0.33,
    };
    coaster(park, &line, &style);
    // Portal frames carry the lift hill.
    let lift = [
        (-1185.0, 11.0),
        (-1174.0, 17.0),
        (-1163.0, 23.0),
        (-1152.0, 30.0),
    ];
    let feet: Vec<_> = lift
        .map(|(x, z)| (park.on(x, -328.0), z))
        .into_iter()
        .collect();
    park.piece([200.0, 700.0], |s| {
        let teal = s.paint(style.legs);
        for (foot, z) in &feet {
            for k in [-1.0, 1.0] {
                let a = *foot + Vec3::Y * k * (3.0 + z * 0.12);
                let b = foot.with_z(z + 2.4) + Vec3::Y * k * 2.6;
                let r = if s.far() { 0.4 } else { 0.32 };
                s.b.tube(teal, a, b, r, r * 0.85, 7, false);
                s.b.tube(teal, b, b.with_y(foot.y), r * 0.8, r * 0.8, 6, false);
            }
        }
    });
    let here = |x: f32, y: f32, z: f32| nearest(&line, park.at(x, y).extend(z));
    let station = here(-1212.0, -330.5, 5.0);
    let base = here(-1196.0, -329.0, 6.0);
    let crest = here(-1140.0, -327.8, 33.1);
    let top = line.frame(crest).0.z + 1.0;
    let end = line.length();
    let leg = |from, to, pull| Leg {
        from,
        to,
        pull,
        top,
    };
    let legs = [
        leg(station, base, Some(2.5)),
        leg(base, crest + 3.0, Some(2.2)),
        leg(crest + 3.0, end - 55.0, None),
        leg(end - 55.0, end + station, Some(4.0)),
    ];
    let ride = Timetable::new(line, station, 70.0, &legs);
    let cars = (0..10).map(|i| i as f32 * 1.65).collect();
    park.show(SUMMER, [80.0, 250.0], Motion::Ride(ride), cars, |s| {
        let (dark, teal) = (s.paint(0x2a2d31), s.paint(0x1f8f92));
        s.b.cuboid(
            dark,
            Vec3::new(-0.5, -0.5, -0.35),
            Vec3::new(0.5, 0.5, 0.05),
        );
        for y in [-0.5, 0.5] {
            let c = Vec3::new(0.0, y, -2.0);
            let half = Vec3::new(0.28, 0.27, 0.65);
            s.b.cuboid(teal, c - half, c + half);
            strut(s, dark, c, c.with_z(-0.2), 0.05);
        }
    });
}

pub fn boomerang(park: &mut Park) {
    let line = path(park, "boomerang");
    let style = Style {
        rail: 0xe0b32a,
        legs: 0xb0608c,
        gauge: 0.6,
        spine: [-0.65, 0.2],
        room: [-1.2, 2.6],
        bay: 9.0,
        leg: 0.34,
    };
    coaster(park, &line, &style);
    // Both lifts end in one tower, with braces toward the station.
    let foot = park.on(-1201.5, -434.0);
    let along = Vec3::new(0.63, 0.777, 0.0);
    park.piece([200.0, 800.0], |s| {
        let pink = s.paint(style.legs);
        let yellow = s.paint(style.rail);
        let across = along.cross(Vec3::Z);
        let r = if s.far() { 0.4 } else { 0.32 };
        let head = |k: f32, z: f32| foot.with_z(z) + across * k * 1.6 + along * 1.2;
        for k in [-1.0, 1.0] {
            let far = foot + along * 9.0 + across * k * 5.0;
            s.b.tube(pink, far, head(k, 35.0), r, r * 0.8, 7, false);
            let near = foot - along * 6.0 + across * k * 6.5;
            s.b.tube(pink, near, head(k, 25.0), r, r * 0.8, 7, false);
        }
        for z in [12.0, 24.0, 35.0] {
            strut(s, pink, head(-1.0, z), head(1.0, z), r * 0.7);
        }
        if !s.far() {
            let deck = foot.with_z(35.4) + along * 0.9;
            for (z, r) in [(0.0, 0.08), (1.1, 0.04)] {
                let c = |a: f32, b: f32| deck + across * a + along * b + Vec3::Z * z;
                let ring = [c(-2.2, -1.2), c(2.2, -1.2), c(2.2, 1.2), c(-2.2, 1.2)];
                for i in 0..4 {
                    strut(s, yellow, ring[i], ring[(i + 1) % 4], r);
                }
            }
        }
        beacon(s, foot.with_z(37.4) + along);
    });
    let station = nearest(&line, park.at(-1236.0, -470.0).extend(1.9));
    let end = line.length();
    let top = line.frame(6.0).0.z;
    let leg = |from, to, pull| Leg {
        from,
        to,
        pull,
        top,
    };
    let legs = [
        leg(station, 17.0, Some(2.0)),
        leg(17.0, end - 14.0, None),
        leg(end - 14.0, end - 3.0, Some(2.0)),
        leg(end - 3.0, 26.0, None),
        leg(26.0, station, Some(4.0)),
    ];
    let ride = Timetable::new(line, station, 55.0, &legs);
    let cars = (0..7).map(|i| i as f32 * 2.0 - 6.0).collect();
    park.show(BOTH, [80.0, 260.0], Motion::Ride(ride), cars, |s| {
        let red = s.paint(0x8a2a6a);
        s.b.cuboid(red, Vec3::new(-0.9, -0.6, 0.1), Vec3::new(0.9, 0.6, 0.6));
        let seat = s.matte(0x1c1c20);
        seats(s, seat, [-0.8, 0.8], 2, 0.5);
    });
}

pub fn sidewinder(park: &mut Park) {
    let line = path(park, "sidewinder");
    let style = Style {
        rail: 0x3fae5a,
        legs: 0x5f7f72,
        gauge: 0.6,
        spine: [-0.6, 0.14],
        room: [-1.2, 2.6],
        bay: 6.0,
        leg: 0.2,
    };
    coaster(park, &line, &style);
    // Bents of the two towers, by the ends of the level track.
    let end = line.length();
    let spans = [[0.0, 32.0], [end - 34.0, end]];
    let (summit, crown) = (17.7, 21.0);
    for span in spans {
        park.piece([130.0, 450.0], |s| {
            let gray = s.paint(0x6d8078);
            let green = s.paint(style.rail);
            let (step, r) = if s.near() {
                (4.0, 0.1)
            } else if s.far() {
                (11.0, 0.24)
            } else {
                (5.5, 0.14)
            };
            let stories = if s.far() { 2 } else { 5 };
            let mut last: Option<[Vec3; 2]> = None;
            for (i, u) in steps(span, step).enumerate() {
                let (p, dir, _) = line.frame(u);
                let right = dir.cross(Vec3::Z).normalize_or(Vec3::X);
                let post = [-1.0, 1.0].map(|k: f32| {
                    let q = p + right * k * 2.1;
                    q.with_z(s.ground(q.truncate()))
                });
                let at = |k: usize, j: u32| {
                    post[k].with_z(post[k].z + (summit - post[k].z) * j as f32 / stories as f32)
                };
                for foot in post {
                    strut(s, gray, foot, foot.with_z(summit + 1.0), r * 1.3);
                }
                for j in 1..=stories {
                    strut(s, gray, at(0, j), at(1, j), r);
                    let (a, b) = if (i as u32 + j).is_multiple_of(2) {
                        (0, 1)
                    } else {
                        (1, 0)
                    };
                    strut(s, gray, at(a, j - 1), at(b, j), r * 0.8);
                    if let Some(l) = last {
                        for (k, foot) in l.into_iter().enumerate() {
                            let back = foot.with_z(at(k, j).z);
                            strut(s, gray, back, at(k, j), r * 0.9);
                            if !s.far() {
                                let low = foot.with_z(at(k, j - 1).z);
                                strut(s, gray, low, at(k, j), r * 0.8);
                            }
                        }
                    }
                }
                last = Some(post);
            }
            for k in [-1.0, 1.0] {
                for z in [0.2, 1.2] {
                    let rail = beside(&line, span, 5.0, k * 2.1, z);
                    s.b.pipe(green, &rail, r * 0.6, 3);
                }
            }
        });
    }
    // The shed at the head of the eastern tower stands above the tracks.
    let (p, dir, _) = line.frame(end - 1.5);
    let (first, back, _) = line.frame(1.5);
    park.piece([200.0, 700.0], |s| {
        let (gray, roof) = (s.paint(0x87958f), s.paint(0x4d6a60));
        for (p, dir) in [(p, dir), (first, -back)] {
            let right = dir.cross(Vec3::Z).normalize_or(Vec3::X);
            let q = |a: f32, b: f32, z: f32| p.with_z(z) + dir * a + right * b;
            for a in [-4.0, 1.4] {
                for b in [-2.3, 2.3] {
                    strut(s, gray, q(a, b, summit), q(a, b, crown), 0.1);
                }
            }
            let ring = [
                q(1.9, 2.8, crown),
                q(1.9, -2.8, crown),
                q(-4.5, -2.8, crown),
            ];
            s.b.quad(roof, [ring[0], ring[2] + right * 5.6, ring[2], ring[1]]);
            s.b.quad(roof, [ring[1], ring[2], ring[2] + right * 5.6, ring[0]]);
        }
    });
    let start = 9.0;
    let top = 23.0;
    let leg = |from, to, pull| Leg {
        from,
        to,
        pull,
        top,
    };
    let legs = [
        leg(start, 24.0, Some(5.0)),
        leg(24.0, end - 22.0, None),
        leg(end - 22.0, end - 9.0, Some(3.0)),
        leg(end - 9.0, end - 24.0, Some(5.0)),
        leg(end - 24.0, 22.0, None),
        leg(22.0, start, Some(3.0)),
    ];
    let ride = Timetable::new(line, start, 45.0, &legs);
    let cars = (0..7).map(|i| i as f32 * 2.0 - 6.0).collect();
    park.show(SUMMER, [80.0, 260.0], Motion::Ride(ride), cars, |s| {
        let body = s.paint(0xd2762a);
        s.b.cuboid(body, Vec3::new(-0.9, -0.55, 0.1), Vec3::new(0.9, 0.55, 0.6));
        let seat = s.matte(0x1c1c20);
        seats(s, seat, [-0.8, 0.8], 2, 0.5);
    });
}

/// Two towers joined by a U, with a skateboard for a train.
pub fn half_pipe(park: &mut Park) {
    let ends = [park.on(-1255.0, -503.0), park.on(-1260.5, -533.0)];
    let dir = (ends[1] - ends[0]).with_z(0.0).normalize();
    let r = ends[0].distance(ends[1]) / 2.0;
    let middle = ends[0].midpoint(ends[1]);
    let line = half_pipe_path(middle, dir, r);
    let across = dir.cross(Vec3::Z);
    let range = [0.0, line.length()];
    park.piece([150.0, 600.0], |s| {
        let orange = s.paint(0xd4582a);
        let blue = s.paint(0x1f5fb8);
        let (step, thin, thick) = if s.near() {
            (1.5, 0.06, 0.13)
        } else if s.far() {
            (5.0, 0.14, 0.32)
        } else {
            (2.5, 0.1, 0.2)
        };
        let chords = [(-0.75, 0.0), (0.75, 0.0), (0.0, -1.5)]
            .map(|(side, rise)| beside(&line, range, step, side, rise));
        for c in &chords {
            s.b.pipe(orange, c, thick, if s.near() { 6 } else { 3 });
        }
        for i in 0..chords[0].len() - 1 {
            for (a, b) in [(0, 2), (1, 2), (0, 1)] {
                strut(s, orange, chords[a][i], chords[b][i], thin);
                if !s.far() {
                    strut(s, orange, chords[a][i], chords[b][i + 1], thin);
                }
            }
        }
        for (end, out) in [(ends[0], -dir), (ends[1], dir)] {
            for (z, reach) in [(15.0, 9.0), (8.0, 5.0)] {
                let head = end.with_z(z) + out * 1.2;
                for k in [-1.0, 1.0] {
                    let foot = end + out * reach * 0.7 + across * k * reach * 0.55;
                    let r = if s.far() { 0.5 } else { 0.42 };
                    s.b.tube(blue, foot, head, r, r * 0.85, 8, false);
                }
            }
            beacon(s, end.with_z(31.0));
        }
        for k in [-1.0, 1.0] {
            let foot = middle + across * k * 4.5;
            s.b.tube(blue, foot, middle.with_z(1.2), 0.4, 0.35, 7, false);
        }
    });
    let station = line.length() / 2.0;
    let ride = Timetable::swing(line, station, 31.0, 9.0, 9);
    park.show(BOTH, [120.0, 400.0], Motion::Ride(ride), vec![0.0], |s| {
        let deck = s.paint(0x6a2f8f);
        let trim = s.paint(0xe8b52a);
        let blue = s.paint(0x2f7fc0);
        s.b.cuboid(deck, Vec3::new(-3.6, -1.1, 0.35), Vec3::new(3.6, 1.1, 0.6));
        s.b.cuboid(
            trim,
            Vec3::new(-3.7, -1.15, 0.42),
            Vec3::new(3.7, 1.15, 0.5),
        );
        for k in [-1.0, 1.0] {
            let tip = Vec3::new(k * 3.6, 0.0, 0.5);
            let a = tip + Vec3::Y * 1.1;
            let b = tip - Vec3::Y * 1.1;
            let kick = Vec3::new(k * 1.3, 0.0, 0.7);
            let q = [a, b, b + kick, a + kick];
            s.b.quad(blue, q);
            s.b.quad(blue, [q[3], q[2], q[1], q[0]]);
            let hub = Vec3::new(k * 1.9, 0.0, 0.6);
            s.b.lathe(trim, hub, &[(0.95, 0.0), (0.95, 0.3), (0.3, 0.5)], 8);
            if !s.far() {
                let seat = s.matte(0x1c1c20);
                for i in 0..8 {
                    let out = Vec2::from_angle(i as f32 / 8.0 * TAU).extend(0.0);
                    let c = hub + out * 1.05 + Vec3::Z * 0.75;
                    s.b.cuboid(seat, c - Vec3::new(0.22, 0.22, 0.5), c + Vec3::splat(0.22));
                }
            }
        }
    });
}

fn half_pipe_path(middle: Vec3, dir: Vec3, r: f32) -> Path {
    show::half_pipe(middle.with_z(middle.z + 2.6), dir, r, 29.0)
}

/// Upright loop with a face of colored lamps.
pub fn brain_drain(park: &mut Park) {
    const R: f32 = 10.3;
    let dir = Vec3::new(14.0, -13.0, 0.0).normalize();
    let side = dir.cross(Vec3::Z);
    let foot = park.on(-1259.0, -552.5);
    let line = circle(foot + Vec3::Z * 1.0, dir, R, 48);
    let center = foot + Vec3::Z * (1.0 + R);
    let spoke =
        move |a: f32, r: f32, w: f32| center + (dir * a.sin() - Vec3::Z * a.cos()) * r + side * w;
    park.piece([150.0, 600.0], move |s| {
        let (purple, green) = (s.paint(0x5a2f96), s.paint(0x4fae3a));
        let n = if s.far() { 16 } else { 40 };
        for i in 0..n {
            let (a, b) = (i as f32 / n as f32 * TAU, (i + 1) as f32 / n as f32 * TAU);
            let upper = (a + b) / 2.0 > PI * 0.42 && (a + b) / 2.0 < PI * 1.58;
            let skin = if upper { purple } else { green };
            let (r0, r1, w) = (R + 0.1, R + 1.2, 0.75);
            let q = |a: f32, r: f32, w: f32| spoke(a, r, w);
            s.b.quad(skin, [q(b, r1, -w), q(a, r1, -w), q(a, r1, w), q(b, r1, w)]);
            s.b.quad(skin, [q(a, r0, -w), q(b, r0, -w), q(b, r0, w), q(a, r0, w)]);
            s.b.quad(skin, [q(a, r0, w), q(b, r0, w), q(b, r1, w), q(a, r1, w)]);
            s.b.quad(
                skin,
                [q(b, r0, -w), q(a, r0, -w), q(a, r1, -w), q(b, r1, -w)],
            );
        }
        // The green shell flares into the base.
        for k in [-1.0, 1.0] {
            let a = foot + dir * k * 9.5 + side * 1.6;
            let b = foot + dir * k * 9.5 - side * 1.6;
            let head = spoke(k * 1.25, R + 1.1, 0.0);
            for (p, q) in [(a, b), (b, a)] {
                s.b.tri(green, [p, q, head]);
            }
            strut(s, green, a, head, 0.25);
            strut(s, green, b, head, 0.25);
        }
        let deck = s.matte(0x7d7f80);
        let f = crate::kit::Frame::facing(foot, side.y.atan2(side.x));
        s.b.bar(deck, &f, -8.5, 8.5, -0.3, 1.0, -3.2, 3.2, 0);
    });
    let hues = [
        Glow::White,
        Glow::Pink,
        Glow::Green,
        Glow::Blue,
        Glow::Gold,
        Glow::Purple,
    ];
    park.glow(BOTH, [90.0, 400.0], Vec::new(), move |s| {
        let n = if s.far() { 24 } else { 72 };
        let r = if s.near() { 0.09 } else { 0.18 };
        for i in 0..n {
            let mat = s.m.glow(hues[i % hues.len()]);
            let at = |k: f32, w: f32| spoke((i as f32 + k) / n as f32 * TAU, R + 0.35, w);
            for w in [-0.8, 0.8] {
                s.b.tube(mat, at(0.0, w), at(0.8, w), r, r, 3, false);
            }
        }
    });
    let half = line.length() / 2.0;
    let ride = Timetable::swing(line, 0.0, half * 1.02, 7.0, 10);
    let cars = (0..5).map(|i| i as f32 * 2.0 - 4.0).collect();
    park.show(BOTH, [90.0, 300.0], Motion::Ride(ride), cars, |s| {
        let body = s.paint(0x57b52f);
        s.b.cuboid(body, Vec3::new(-0.9, -0.6, 0.0), Vec3::new(0.9, 0.6, 0.5));
        let seat = s.matte(0x202024);
        seats(s, seat, [-0.8, 0.8], 2, 0.4);
    });
}

/// Lattice mast with a square plan.
pub fn mast(s: &mut Stage, skin: Skin, foot: Vec3, head: Vec3, width: f32, bays: u32) {
    let axis = (head - foot).normalize();
    let x = axis.cross(Vec3::Y).normalize_or(Vec3::X);
    let y = axis.cross(x);
    let w = width / 2.0;
    let corner = [(-w, -w), (w, -w), (w, w), (-w, w)].map(|(a, b)| x * a + y * b);
    if s.far() {
        strut(s, skin, foot, head, width * 0.42);
        return;
    }
    let bays = if s.near() { bays } else { bays / 2 };
    let r = if s.near() { 0.04 } else { 0.07 };
    for i in 0..4 {
        let (a, b) = (corner[i], corner[(i + 1) % 4]);
        lattice(
            &mut s.b,
            skin,
            foot + a,
            head + a,
            foot + b,
            head + b,
            bays,
            r,
        );
    }
}
