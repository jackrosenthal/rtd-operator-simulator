//! Twister III: white timber bents under a laminated track.

use glam::{Vec2, Vec3};

use super::track::{beside, chunks, clears, nearest, path, steps};
use super::{Park, SUMMER, strut};
use crate::kit::Skin;
use crate::landmarks::Stage;
use crate::landmarks::show::{Leg, Motion, Path, Timetable};

/// Meters between bents: nine feet.
const BAY: f32 = 2.74;
const STORY: f32 = 3.05;
/// From the center line to the posts.
const HALF: f32 = 1.05;
/// Trains need this space below and above the track.
const ROOM: [f32; 2] = [-0.5, 2.6];

/// Vertical frame across the track.
struct Bent {
    along: f32,
    /// Tops of the two posts, left first.
    top: [Vec3; 2],
    /// Feet and heads of the raking legs, where there are any.
    rake: [Option<[Vec3; 2]>; 2],
    ground: f32,
}

fn bent(path: &Path, along: f32, ground: &dyn Fn(Vec2) -> f32) -> Bent {
    let (p, dir, up) = path.frame(along);
    let right = dir.cross(Vec3::Z).normalize_or(Vec3::X);
    let across = dir.cross(up);
    let g = ground(p.truncate());
    let ahead = path.frame(along + 6.0).1 - path.frame(along - 6.0).1;
    let bend = ahead.dot(right);
    let side = |k: f32| p + right * (k * HALF) + Vec3::Z * (across.z * k * HALF - 0.35);
    let top = [side(-1.0), side(1.0)];
    let rake = |k: f32| {
        let head = side(k) - Vec3::Z * 0.6;
        let h = head.z - g;
        // The outside of a curve leans hardest.
        let lean = if bend * k < -0.12 { 0.3 } else { 0.13 };
        let foot = head + right * (k * (h * lean).min(6.0));
        (h > 4.5).then(|| [foot.with_z(ground(foot.truncate())), head])
    };
    Bent {
        along,
        top,
        rake: [rake(-1.0), rake(1.0)],
        ground: g,
    }
}

fn timber(s: &mut Stage, path: &Path, range: [f32; 2], paint: Skin) {
    let (every, r) = match (s.near(), s.far()) {
        (true, _) => (1, 0.062),
        (_, false) => (2, 0.1),
        _ => (4, 0.2),
    };
    let bay = BAY * every as f32;
    let story = if s.far() { STORY * 3.0 } else { STORY };
    let ground = |p: Vec2| s.ground(p);
    let bents: Vec<Bent> = steps(range, bay).map(|u| bent(path, u, &ground)).collect();
    let mut members: Vec<(f32, Vec3, Vec3, f32)> = Vec::new();
    let flip = |i: usize, j: u32| (i as u32 + j).is_multiple_of(2);
    for (i, b) in bents.iter().enumerate() {
        let mut add = |a: Vec3, z: Vec3, k: f32| members.push((b.along, a, z, r * k));
        let [left, right] = b.top;
        let post = |k: usize, z: f32| b.top[k].with_z(z.min(b.top[k].z));
        let height = left.z.min(right.z) - b.ground;
        for k in 0..2 {
            // Posts break where trains pass, so test them by the story.
            let n = (height / story).ceil().max(1.0) as u32;
            for j in 0..n {
                let z = |j: u32| b.ground + (b.top[k].z - b.ground) * j as f32 / n as f32;
                add(post(k, z(j)), post(k, z(j + 1)), 1.25);
            }
            if let Some([foot, head]) = b.rake[k] {
                add(foot, head, 1.25);
            }
        }
        add(left, right, 1.6);
        let stories = (height / story) as u32;
        let last = bents.get(i + 1);
        for j in 0..=stories {
            let z = b.ground + story * j as f32;
            let floor = |b: &Bent, k: usize, z: f32| match b.rake[k] {
                Some([foot, head]) if z < head.z => {
                    foot.lerp(head, ((z - foot.z) / (head.z - foot.z)).clamp(0.0, 1.0))
                }
                _ => b.top[k].with_z(z),
            };
            if j > 0 && z < left.z.min(right.z) {
                add(floor(b, 0, z), floor(b, 1, z), 1.0);
            }
            let next = z + story;
            if next < left.z.min(right.z) + 0.5 {
                if flip(i, j) {
                    add(post(0, z), post(1, next), 0.8);
                } else {
                    add(post(1, z), post(0, next), 0.8);
                }
                for k in 0..2 {
                    if b.rake[k].is_some() && !s.far() {
                        add(floor(b, k, z), post(k, next), 0.8);
                    }
                }
            }
            let Some(n) = last else { continue };
            for k in 0..2 {
                let open = n.top[k].z.min(b.top[k].z);
                if j > 0 && z < open {
                    add(post(k, z), n.top[k].with_z(z), 0.9);
                    if b.rake[k].is_some() && n.rake[k].is_some() {
                        add(floor(b, k, z), floor(n, k, z), 0.9);
                    }
                }
                if next < open && !s.far() {
                    let (p, q) = if flip(i, j) { (z, next) } else { (next, z) };
                    add(post(k, p), n.top[k].with_z(q), 0.8);
                }
            }
        }
    }
    for (along, a, z, r) in members {
        if a.distance(z) > 0.2 && clears(path, along, [a, z], ROOM, 1.35) {
            strut(s, paint, a, z, r);
        }
    }
}

fn deck(s: &mut Stage, path: &Path, range: [f32; 2], paint: Skin) {
    let wood = s.matte(0x8b7a68);
    let steel = s.paint(0x5b5550);
    if s.far() {
        let line = beside(path, range, 6.0, 0.0, -0.1);
        s.b.pipe(wood, &line, 0.42, 3);
        return;
    }
    let (step, sides) = if s.near() { (1.4, 4) } else { (2.8, 3) };
    for k in [-1.0, 1.0] {
        let stack = beside(path, range, step, k * 0.56, -0.16);
        s.b.pipe(wood, &stack, if s.near() { 0.16 } else { 0.22 }, sides);
        let rail = beside(path, range, BAY, k * 1.25, 1.0);
        s.b.pipe(paint, &rail, if s.near() { 0.045 } else { 0.08 }, sides);
        if s.near() {
            let strip = beside(path, range, step, k * 0.54, 0.0);
            s.b.pipe(steel, &strip, 0.05, 4);
            let knee = beside(path, range, BAY, k * 1.25, 0.5);
            s.b.pipe(paint, &knee, 0.035, 3);
        }
    }
    let every = if s.near() { BAY / 3.0 } else { BAY };
    for (i, u) in steps(range, every).enumerate() {
        let (p, dir, up) = path.frame(u);
        let across = dir.cross(up);
        let r = if s.near() { 0.09 } else { 0.14 };
        let tie = [-1.0, 1.0].map(|k: f32| p + across * (k * 1.25) - up * 0.36);
        s.b.tube(wood, tie[0], tie[1], r, r, 4, false);
        if s.near() && i.is_multiple_of(3) {
            for foot in tie {
                strut(s, paint, foot, foot + up * 1.35, 0.04);
            }
        }
    }
}

/// Lead car of the storm-chasing trains, with the track's center line at the
/// origin.
fn car(s: &mut Stage) {
    let (blue, orange) = (s.paint(0x24489a), s.paint(0xe0702a));
    let at = |x, y, z| Vec3::new(x, y, z);
    s.b.cuboid(blue, at(-1.35, -0.62, 0.15), at(1.35, 0.62, 0.75));
    s.b.cuboid(orange, at(-1.37, -0.64, 0.5), at(1.37, 0.64, 0.6));
    if !s.far() {
        let seat = s.matte(0x1c1c20);
        super::track::seats(s, seat, [-1.3, 1.1], 3, 0.6);
    }
}

pub fn twister(park: &mut Park) {
    let line = path(park, "twister");
    for range in chunks(&line, 100.0) {
        park.piece([130.0, 420.0], |s| {
            let paint = s.matte(0xdcddd8);
            timber(s, &line, range, paint);
            deck(s, &line, range, paint);
        });
    }
    let here = |x: f32, y: f32, z: f32| nearest(&line, park.at(x, y).extend(z));
    let station = here(-1235.0, -711.0, 1.7);
    let lift = here(-1255.0, -700.0, 5.0);
    let crest = here(-1256.0, -622.0, 30.0);
    let top = line.frame(crest).0.z + 1.0;
    let end = line.length();
    let leg = |from, to, pull| Leg {
        from,
        to,
        pull,
        top,
    };
    let legs = [
        leg(station, lift, Some(4.0)),
        leg(lift, crest + 6.0, Some(3.0)),
        leg(crest + 6.0, end - 40.0, None),
        leg(end - 40.0, end, Some(6.0)),
        leg(end, end + station, Some(2.5)),
    ];
    let ride = Timetable::new(line.clone(), station, 60.0, &legs);
    let cars = (0..3).map(|i| i as f32 * 3.0).collect();
    park.show(SUMMER, [90.0, 300.0], Motion::Ride(ride), cars, car);
    blue_shed(park);
}

/// Workshop under the station's curve.
fn blue_shed(park: &mut Park) {
    let c = park.on(-1260.0, -688.0);
    park.piece([150.0, 500.0], |s| {
        let (wall, roof) = (s.matte(0x9fb3c4), s.matte(0x3f6fae));
        let lo = c + Vec3::new(-2.5, -5.0, -0.5);
        s.b.cuboid(wall, lo, c + Vec3::new(2.5, 5.0, 2.8));
        for k in [-1.0, 1.0] {
            let eave = |y: f32| c + Vec3::new(k * 2.9, y, 2.7);
            let ridge = |y: f32| c + Vec3::new(0.0, y, 4.0);
            let (p, q) = (5.3 * k, -5.3 * k);
            s.b.quad(roof, [eave(q), eave(p), ridge(p), ridge(q)]);
        }
    });
}
