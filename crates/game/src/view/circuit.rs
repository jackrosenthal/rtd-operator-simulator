//! What stands along a race course: walls, boards, the start, and pickups.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{DVec3, Quat, Vec2, Vec3};
use rtd_procgen::kit::{Builder, Frame, Rng, Skin, rgb};
use rtd_procgen::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use rtd_race::bus::{Bus, LEVELS};
use rtd_race::race::{GO, Race, Track};
use rtd_race::{DT, SEATS};
use rtd_render::{Instance, InstanceId, Lod, MeshHandle, Scene, Spray, Transform};
use rtd_traffic::{Prop, PropKind};

use super::View;
use crate::race::pavement::Pavement;

const RED: u32 = 0xc8202e;
const WHITE: u32 = 0xf1f1ed;
const INK: u32 = 0x15181c;
const YELLOW: u32 = 0xffc81e;

/// Meters of wall in one mesh, and in one color.
const CHUNK: f32 = 80.0;
const PIECE: f32 = 2.0;
/// Meters which the wall leaves to the edge, since corners of a bus swing out.
const GAP: f32 = 0.12;
/// Meters outward and up, from the foot at the street around to the other foot.
const PROFILE: [Vec2; 7] = [
    Vec2::new(0.0, -0.1),
    Vec2::new(0.0, 0.1),
    Vec2::new(0.17, 0.35),
    Vec2::new(0.22, 0.95),
    Vec2::new(0.36, 0.95),
    Vec2::new(0.41, 0.35),
    Vec2::new(0.58, -0.1),
];
const HIGH: f32 = 0.95;
/// Bends tighter than this many per meter have chevrons on the outside.
const BEND: f32 = 0.014;
/// Meters between two boards on straight streets.
const BOARDS: f32 = 48.0;

const LINES: [&str; 8] = [
    "STOP REQUESTED",
    "HOLD ON, PLEASE",
    "WATCH THE TAIL SWING",
    "EXPRESS TO THE FINISH",
    "NEXT STOP: VICTORY",
    "EXACT CHANGE ONLY",
    "BUSES YIELD TO NOBODY",
    "PLEASE STAY SEATED",
];

/// Meters from the street to the middle of a pickup.
const FLOAT: f64 = 1.75;
/// Streaks behind each bus.
const STREAKS: usize = 6;

/// Meters above the street of the board over the start, and where the posts
/// stand beyond the edges.
const BEAM: [f32; 2] = [6.6, 8.3];
const POST: f32 = 0.95;

struct Pickup {
    id: InstanceId,
    home: DVec3,
    /// From 0 to 1.
    size: f32,
}

/// Lights at the rear of one bus.
struct Glow {
    /// Two jets, and the streaks of a slide in each color.
    jets: [InstanceId; 2],
    streaks: [[InstanceId; STREAKS]; 3],
}

pub struct Circuit {
    meshes: Vec<MeshHandle>,
    fixed: Vec<InstanceId>,
    /// Lamps of the start, three red and one green.
    lamps: Vec<InstanceId>,
    pickups: Vec<Pickup>,
    glows: Vec<Glow>,
    /// Where each cone of the race stands in the world.
    cones: Vec<(Vec2, DVec3)>,
    /// Boards with flashing arrows.
    arrows: Vec<Prop>,
}

/// Where a bus is, for the lights and the smoke behind.
pub struct Trail {
    pub bus: Bus,
    /// The middle of the rear bumper on the ground, and the direction ahead.
    pub rear: DVec3,
    pub heading: f32,
    pub width: f32,
}

/// Builds near an origin, where 32 bits suffice.
struct Site<'a> {
    pave: &'a Pavement,
    origin: DVec3,
}

impl Site<'_> {
    fn point(&self, along: f32, offset: f32, up: f32) -> Vec3 {
        (self.pave.at(along, offset) - self.origin).as_vec3() + Vec3::Z * up
    }

    /// A point of the wall on the left (1) or the right (-1).
    fn wall(&self, along: f32, side: f32, out: f32, up: f32) -> Vec3 {
        let s = self.pave.course.station(along);
        let edge = if side > 0.0 { s.left } else { s.right };
        self.point(along, side * (edge + out), up)
    }

    /// Faces the street above the wall, from the reader's left to the right.
    fn board(&self, from: f32, to: f32, side: f32) -> (Frame, f32) {
        let out = GAP + 0.27;
        let (a, b) = if side > 0.0 { (from, to) } else { (to, from) };
        let (a, b) = (self.wall(a, side, out, HIGH), self.wall(b, side, out, HIGH));
        (Frame::wall(a, b), a.distance(b))
    }
}

impl Circuit {
    pub fn new(view: &mut View, pave: &Pavement, track: &Track) -> Self {
        let palette = view.palette.clone();
        let p = &*palette;
        let scene = &mut view.scene;
        scene.label = "race course";
        let mut out = Self {
            meshes: Vec::new(),
            fixed: Vec::new(),
            lamps: Vec::new(),
            pickups: Vec::new(),
            glows: Vec::new(),
            cones: Vec::new(),
            arrows: arrows(pave),
        };
        let length = pave.course.length;
        let chunks = (length / CHUNK).round().max(1.0) as usize;
        let each = length / chunks as f32;
        for i in 0..chunks {
            let from = i as f32 * each;
            let site = Site {
                pave,
                origin: pave.at(from + each / 2.0, 0.0),
            };
            for side in [1.0, -1.0] {
                let mut b = Builder::new();
                wall(&mut b, p, &site, [from, from + each], side);
                boards(&mut b, p, &site, [from, from + each], side);
                out.fix(scene, p, b, Transform::at(site.origin));
            }
        }
        let site = Site {
            pave,
            origin: pave.at(0.0, 0.0),
        };
        let at = Transform::at(site.origin);
        let mut b = Builder::new();
        gantry(&mut b, p, &site);
        paint(&mut b, p, &site);
        out.fix(scene, p, b, at);
        for (lamp, c, n) in lamps(&site) {
            let mut b = Builder::new();
            b.disc(p.lamp(lamp), c, n, 0.32, 24);
            let id = out.fix(scene, p, b, at);
            out.lamps.push(id);
        }
        let mut b = Builder::new();
        crate_of(&mut b, p);
        let mesh = out.keep(p, b);
        for home in track.boxes() {
            let along = nearest(track, home);
            let home = pave.world(home, pave.under(home, along)) + DVec3::Z * FLOAT;
            let id = scene.add(Instance::new(mesh, Transform::at(home)));
            out.pickups.push(Pickup {
                id,
                home,
                size: 1.0,
            });
        }
        out.light(scene, p, track.bodies.len());
        out
    }

    fn keep(&mut self, p: &Palette, b: Builder) -> MeshHandle {
        let mesh = p.uploader().upload_lods(&[Lod {
            mesh: b.finish(),
            screen_size: 0.001,
        }]);
        self.meshes.push(mesh);
        mesh
    }

    fn fix(&mut self, scene: &mut Scene, p: &Palette, b: Builder, at: Transform) -> InstanceId {
        let mesh = self.keep(p, b);
        let id = scene.add(Instance::new(mesh, at));
        self.fixed.push(id);
        id
    }

    fn light(&mut self, scene: &mut Scene, p: &Palette, count: usize) {
        let mut b = Builder::new();
        for (lamp, long, wide) in [
            (Lamp::SignalOrange, 1.0, 0.16),
            (Lamp::SignalYellow, 0.72, 0.1),
            (Lamp::SignalWhite, 0.4, 0.06),
        ] {
            b.tube(
                p.lamp(lamp),
                Vec3::ZERO,
                Vec3::NEG_X * long,
                wide,
                0.01,
                10,
                true,
            );
        }
        let jet = self.keep(p, b);
        let streaks = [Lamp::SignalWhite, Lamp::SignalOrange, Lamp::SignalRed].map(|lamp| {
            let mut b = Builder::new();
            b.tube(
                p.lamp(lamp),
                Vec3::ZERO,
                Vec3::NEG_X * 0.55,
                0.025,
                0.004,
                5,
                true,
            );
            self.keep(p, b)
        });
        let mut dark = |mesh| {
            let mut i = Instance::new(mesh, Transform::default());
            (i.visible, i.cast_shadows) = (false, false);
            scene.add(i)
        };
        for _ in 0..count.min(SEATS) {
            self.glows.push(Glow {
                jets: [jet; 2].map(&mut dark),
                streaks: streaks.map(|m| [m; STREAKS].map(&mut dark)),
            });
        }
    }

    /// Moves what moves.  `time` counts seconds without end.
    pub fn update(
        &mut self,
        view: &mut View,
        pave: &Pavement,
        race: &Race,
        trails: &[Trail],
        time: f64,
        dt: f32,
    ) {
        let scene = &mut view.scene;
        let lit = countdown(race.step);
        for (k, id) in self.lamps.iter().enumerate() {
            scene.instance_mut(*id).emissive = if lit[k] { 1.0 } else { 0.02 };
        }
        for (k, b) in self.pickups.iter_mut().enumerate() {
            let there = race.taken.get(k).is_some_and(|&t| t <= race.step);
            let goal = if there { 1.0 } else { 0.0 };
            let pace = if there { 5.0 } else { 12.0 };
            b.size += (goal - b.size).clamp(-pace * dt, pace * dt);
            scene.instance_mut(b.id).visible = b.size > 0.02;
            let phase = time + k as f64 * 0.7;
            let turn = Quat::from_rotation_z((phase * 1.6).rem_euclid(f64::from(TAU)) as f32);
            let up = DVec3::Z * (phase * 2.1).sin() * 0.12;
            let mut at = Transform::new(b.home + up, turn);
            at.scale = Vec3::splat(b.size.max(0.02));
            scene.set_transform(b.id, at);
        }
        for (g, t) in self.glows.iter().zip(trails) {
            g.update(scene, t, time);
            scene.spray.extend(smoke(t));
        }
        self.cones
            .retain(|(p, _)| race.cones.iter().any(|c| c.position == *p));
        for c in &race.cones {
            if self.cones.iter().all(|(p, _)| *p != c.position) {
                self.cones.push((c.position, on_street(pave, c.position)));
            }
        }
        let mut props = self.arrows.clone();
        props.extend(self.cones.iter().map(|&(_, position)| Prop {
            kind: PropKind::Barrel,
            position,
            heading: 0.0,
        }));
        let palette = view.palette.clone();
        view.props.update(&mut view.scene, &palette, &props, time);
    }

    pub fn strike(self, view: &mut View) {
        let scene = &mut view.scene;
        let glows = self.glows.iter();
        let glows = glows.flat_map(|g| g.jets.iter().chain(g.streaks.iter().flatten()));
        let pickups = self.pickups.iter().map(|b| &b.id);
        for &id in self.fixed.iter().chain(pickups).chain(glows) {
            scene.remove(id);
        }
        view.props.clear(scene);
        for m in self.meshes {
            view.palette.uploader().free_mesh(m);
        }
    }
}

/// The place in the world, wherever along the course that is.
fn on_street(pave: &Pavement, p: Vec2) -> DVec3 {
    /// Meters between two looks.
    const APART: f32 = 20.0;
    let looks = (pave.course.length / APART) as usize;
    let off = |&(along, offset): &(f32, f32)| {
        let there = pave.course.station(along).at(offset);
        there.distance_squared(p)
    };
    let (along, offset) = (0..=looks)
        .map(|i| pave.course.locate(p, i as f32 * APART))
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .unwrap_or_default();
    pave.world(p, pave.height(along, offset))
}

/// Meters along the course of a row of pickups close to `p`.
fn nearest(track: &Track, p: Vec2) -> f32 {
    let away = |along: f32| track.course.station(along).middle.distance_squared(p);
    let rows = track.course.pickups.iter().copied();
    rows.min_by(|&a, &b| away(a).total_cmp(&away(b)))
        .unwrap_or(0.0)
}

/// Which lamps of the start are lit: the red ones one by one, and then green.
fn countdown(step: u32) -> [bool; 4] {
    let left = (GO as f32 - step as f32) * DT;
    let red = |after: f32| left > 0.0 && left <= after;
    [red(3.0), red(2.0), red(1.0), left <= 0.0 && left > -4.0]
}

impl Glow {
    fn update(&self, scene: &mut Scene, t: &Trail, time: f64) {
        let turn = Quat::from_rotation_z(t.heading);
        let place = |v: Vec3| t.rear + (turn * v).as_dvec3();
        let boost = (t.bus.boost / 0.35).min(1.0);
        for (k, id) in self.jets.iter().enumerate() {
            let side = if k == 0 { 1.0 } else { -1.0 };
            let flicker = 0.85 + 0.15 * (time * 47.0 + k as f64 * 2.0).sin() as f32;
            let mut at = Transform::new(place(Vec3::new(-0.05, side * 0.75, 0.62)), turn);
            at.scale = Vec3::new((1.9 * boost * flicker).max(0.02), 1.0, 1.0);
            scene.instance_mut(*id).visible = boost > 0.05;
            scene.set_transform(*id, at);
        }
        let level = if t.bus.slide == 0 { 0 } else { t.bus.level() };
        for (l, row) in self.streaks.iter().enumerate() {
            for (k, id) in row.iter().enumerate() {
                let on = level == l + 1;
                if scene.instance(*id).visible != on {
                    scene.instance_mut(*id).visible = on;
                }
                if !on {
                    continue;
                }
                // Each streak flies up from a rear tire, again and again.
                let turns = time * 3.6 + k as f64 / STREAKS as f64;
                let (age, round) = (turns.fract() as f32, turns.floor() as f32);
                let mut rng = Rng::at(round, k as f32);
                let (a, b) = (rng.unit(), rng.unit());
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let way = Vec3::new(-5.0 - 2.0 * a, side * (0.8 + b), 2.6 + 1.2 * a);
                let from = Vec3::new(2.6, side * t.width * 0.46, 0.12);
                let spot = from + way * age * 0.3 + Vec3::NEG_Z * (2.6 * (age * 0.3).powi(2) * 9.8);
                let lean = Quat::from_rotation_arc(Vec3::NEG_X, way.normalize());
                let mut at = Transform::new(place(spot), turn * lean);
                at.scale = Vec3::splat(1.0 - 0.6 * age);
                scene.set_transform(*id, at);
            }
        }
    }
}

/// Smoke from the rear tires of a bus which slides.
fn smoke(t: &Trail) -> Option<Spray> {
    let ahead = Vec2::from_angle(t.bus.heading);
    let aside = t.bus.velocity.dot(ahead.perp()).abs();
    let amount = ((aside - 2.0) / 7.0).clamp(0.0, 1.0);
    (amount > 0.05).then(|| Spray {
        position: t.rear + DVec3::Z * 0.35,
        trail: (t.bus.velocity * -0.35).extend(0.9),
        radius: t.width * 0.6,
        density: amount * 0.22,
    })
}

/// One quad between two stations and two points of a profile, which faces the
/// street on the left side.
fn face(b: &mut Builder, skin: Skin, q: [Vec3; 4], side: f32) {
    let [p0, p1, p2, p3] = q;
    b.quad(skin, if side > 0.0 { q } else { [p1, p0, p3, p2] });
}

fn wall(b: &mut Builder, p: &Palette, site: &Site<'_>, [from, to]: [f32; 2], side: f32) {
    let count = ((to - from) / PIECE).round().max(2.0) as usize;
    let at = |i: usize| from + (to - from) * i as f32 / count as f32;
    let row = |i: usize| PROFILE.map(|q| site.wall(at(i), side, GAP + q.x, q.y));
    let mut near = row(0);
    for i in 0..count {
        let far = row(i + 1);
        let skin = Skin::new(p.satin, rgb(if i % 2 == 0 { RED } else { WHITE }));
        for k in 0..PROFILE.len() - 1 {
            face(b, skin, [near[k], far[k], far[k + 1], near[k + 1]], side);
        }
        near = far;
    }
}

/// Chevrons around bends, and something to read on the straight streets.
fn boards(b: &mut Builder, p: &Palette, site: &Site<'_>, [from, to]: [f32; 2], side: f32) {
    let course = &site.pave.course;
    // Outside of a bend to the left is on the right.
    let outside = |along: f32| course.station(along).curve * -side > BEND;
    let count = ((to - from) / 4.0).round().max(1.0) as usize;
    let each = (to - from) / count as f32;
    for i in 0..count {
        let along = from + i as f32 * each;
        if outside(along + each / 2.0) {
            chevron(
                b,
                p,
                &site.board(along + 0.15, along + each - 0.15, side),
                side,
            );
        }
    }
    let first = (from / BOARDS).ceil() as usize;
    for k in first..(to / BOARDS).ceil() as usize {
        let odd = k % 2 == 1;
        if odd != (side > 0.0) {
            continue;
        }
        let along = k as f32 * BOARDS;
        let straight = (0..=4).all(|i| {
            let s = course.station(along + 2.0 * i as f32);
            s.curve.abs() < 0.006
        });
        if along < 24.0 || along > course.length - 100.0 || !straight {
            continue;
        }
        slogan(
            b,
            p,
            &site.board(along, along + 8.0, side),
            LINES[k / 2 % LINES.len()],
        );
    }
}

fn backed(b: &mut Builder, p: &Palette, f: &Frame, wide: f32, [low, high]: [f32; 2]) {
    let gray = Skin::new(p.matte, rgb(0x6d7278));
    b.bar(gray, f, 0.0, wide, low, high, -0.05, 0.0, 0);
    for u in [0.3, wide - 0.3] {
        b.bar(
            gray,
            f,
            u - 0.04,
            u + 0.04,
            -0.4,
            low + 0.1,
            -0.09,
            -0.05,
            0,
        );
    }
}

fn chevron(b: &mut Builder, p: &Palette, (f, wide): &(Frame, f32), side: f32) {
    let (low, high) = (0.12, 1.12);
    backed(b, p, f, *wide, [low, high]);
    b.rect(p.sheeted(rgb(YELLOW)), f, 0.0, *wide, low, high, 0.004);
    let black = Skin::new(p.matte, rgb(INK));
    // The way ahead runs to the reader's right on the left side of the street.
    let way = side;
    let middle = (low + high) / 2.0;
    let count = 2;
    for k in 0..count {
        let u = wide * (k as f32 + 0.5) / count as f32;
        let at = |along: f32, up: f32| f.at(u + way * along, middle + up, 0.008);
        for up in [1.0, -1.0] {
            // Half of an arrow's head.
            let q = [
                at(-0.42, 0.42 * up),
                at(0.02, 0.42 * up),
                at(0.42, 0.0),
                at(-0.02, 0.0),
            ];
            let turned = way * up > 0.0;
            b.quad(black, if turned { [q[3], q[2], q[1], q[0]] } else { q });
        }
    }
}

fn slogan(b: &mut Builder, p: &Palette, (f, wide): &(Frame, f32), text: &str) {
    let (low, high) = (0.1, 1.0);
    backed(b, p, f, *wide, [low, high]);
    b.rect(p.sheeted(rgb(WHITE)), f, 0.0, *wide, low, high, 0.004);
    let red = p.sheeted(rgb(RED));
    b.rect(red, f, 0.0, *wide, low, low + 0.07, 0.007);
    b.rect(red, f, 0.0, *wide, high - 0.07, high, 0.007);
    let middle = (low + high) / 2.0;
    p.logo(b, &f.moved(0.6, middle, 0.0), Logo::Square, 0.6);
    let style = Text::new(Font::Sans, 0.36, rgb(RED)).ink(Ink::Reflective);
    let room = wide - 1.5;
    p.write_within(
        b,
        f,
        style,
        [1.15 + room / 2.0, middle - 0.18, 0.01],
        room,
        text,
    );
}

/// Boards with flashing arrows at the sharpest places of the course.
fn arrows(pave: &Pavement) -> Vec<Prop> {
    let course = &pave.course;
    let count = (course.length / 2.0) as usize;
    let curve = |i: usize| course.station(i as f32 * 2.0).curve;
    let mut out = Vec::new();
    let mut i = 0;
    while i < count {
        if curve(i).abs() < 0.03 {
            i += 1;
            continue;
        }
        let from = i;
        while i < count && curve(i).abs() >= 0.03 {
            i += 1;
        }
        let peak = (from..i)
            .max_by(|&a, &b| curve(a).abs().total_cmp(&curve(b).abs()))
            .unwrap_or(from);
        let along = peak as f32 * 2.0;
        let s = course.station(along);
        let left = s.curve > 0.0;
        let offset = if left { -s.right - 1.7 } else { s.left + 1.7 };
        let position = pave.world(s.at(offset), pave.height(along, offset));
        // Faces those who drive toward the bend.
        let toward = course.station(along - 32.0).middle - s.at(offset);
        out.push(Prop {
            kind: if left {
                PropKind::ArrowLeft
            } else {
                PropKind::ArrowRight
            },
            position,
            heading: f64::from(toward.to_angle()),
        });
    }
    out
}

/// The post on each side of the start, and the frame of the beam, which faces
/// the buses on the grid.
fn beam(site: &Site<'_>) -> (Frame, f32) {
    let s = site.pave.course.station(0.0);
    let left = site.wall(0.0, 1.0, POST, 0.0);
    let right = site.wall(0.0, -1.0, POST, 0.0);
    let wide = left.distance(right);
    let middle = (left + right) / 2.0;
    let foot = middle.with_z(left.z.min(right.z));
    (Frame::facing(foot, s.forward.to_angle() + PI), wide)
}

fn gantry(b: &mut Builder, p: &Palette, site: &Site<'_>) {
    let (f, wide) = beam(site);
    let steel = Skin::new(p.satin, rgb(0x2a3138));
    let half = wide / 2.0;
    let [low, high] = BEAM;
    for u in [-half, half] {
        for (du, dd) in [(-0.22, -0.22), (0.22, -0.22), (-0.22, 0.22), (0.22, 0.22)] {
            let foot = f.at(u + du, -0.2, dd);
            b.tube(steel, foot, f.at(u + du, high, dd), 0.05, 0.05, 8, true);
        }
        let mut v = 0.0;
        while v < high - 0.7 {
            for d in [-0.22, 0.22] {
                let (a, c) = (f.at(u - 0.22, v, d), f.at(u + 0.22, v + 0.7, d));
                b.tube(steel, a, c, 0.025, 0.025, 6, false);
            }
            v += 0.7;
        }
    }
    b.bar(steel, &f, -half, half, low, high, -0.25, 0.2, 0);
    let course = &site.pave.course;
    for g in [f, f.flipped()] {
        let red = p.sheeted(rgb(RED));
        b.rect(
            red,
            &g,
            -half + 0.3,
            half - 0.3,
            low + 0.1,
            high - 0.1,
            0.26,
        );
        let white = Text::new(Font::Sans, 0.62, rgb(WHITE)).ink(Ink::Reflective);
        let name = course.name.to_uppercase();
        let room = half - 1.4;
        let left = white.align(Align::Left);
        p.write_within(b, &g, left, [-half + 1.7, low + 0.72, 0.27], room, &name);
        let small = Text::new(Font::Sans, 0.34, rgb(WHITE)).ink(Ink::Reflective);
        let small = small.align(Align::Left);
        p.write_within(
            b,
            &g,
            small,
            [-half + 1.7, low + 0.26, 0.27],
            room,
            "START AND FINISH",
        );
        p.logo(
            b,
            &g.moved(-half + 0.95, (low + high) / 2.0, 0.262),
            Logo::Square,
            1.05,
        );
        // A checkered end.
        for i in 0..4 {
            for j in 0..6 {
                let color = if (i + j) % 2 == 0 { WHITE } else { INK };
                let (u, v) = (half - 1.5 + 0.25 * i as f32, low + 0.1 + 0.25 * j as f32);
                b.rect(p.flat(rgb(color)), &g, u, u + 0.25, v, v + 0.25, 0.265);
            }
        }
    }
    // The box around the lamps hangs below the beam.
    let black = Skin::new(p.satin, rgb(INK));
    b.bar(black, &f, -1.9, 1.9, low - 0.95, low + 0.02, -0.12, 0.16, 0);
}

fn lamps(site: &Site<'_>) -> [(Lamp, Vec3, Vec3); 4] {
    let (f, _) = beam(site);
    let lamp = |k: usize, lamp| {
        let u = -1.35 + 0.9 * k as f32;
        (lamp, f.at(u, BEAM[0] - 0.47, 0.17), f.n)
    };
    [
        lamp(0, Lamp::SignalRed),
        lamp(1, Lamp::SignalRed),
        lamp(2, Lamp::SignalRed),
        lamp(3, Lamp::SignalGreen),
    ]
}

/// The checkered line, and the places of the grid.
fn paint(b: &mut Builder, p: &Palette, site: &Site<'_>) {
    const UP: f32 = 0.02;
    let s = site.pave.course.station(0.0);
    let wide = s.left + s.right;
    let count = (wide / 0.6).round() as usize;
    let each = wide / count as f32;
    let white = p.flat(rgb(WHITE));
    let mut patch = |skin: Skin, a: f32, z: f32, right: f32, left: f32| {
        b.quad(
            skin,
            [
                site.point(a, right, UP),
                site.point(z, right, UP),
                site.point(z, left, UP),
                site.point(a, left, UP),
            ],
        );
    };
    for i in 0..count {
        for j in 0..3 {
            let color = if (i + j) % 2 == 0 { WHITE } else { INK };
            let right = -s.right + each * i as f32;
            let a = 0.6 * j as f32;
            patch(p.flat(rgb(color)), a, a + 0.6, right, right + each);
        }
    }
    let course = &site.pave.course;
    for place in 0..SEATS {
        let (at, _, along) = course.grid(place);
        let (_, offset) = course.locate(at, along);
        let front = along + 6.6;
        let (right, left) = (offset - 1.6, offset + 1.6);
        patch(white, front, front + 0.15, right, left);
        patch(white, front - 1.6, front, right, right + 0.15);
        patch(white, front - 1.6, front, left - 0.15, left);
    }
}

/// A box with RTD's logo on each side, around the origin.
fn crate_of(b: &mut Builder, p: &Palette) {
    const HALF: f32 = 0.62;
    let white = Skin::new(p.satin, rgb(WHITE));
    let red = Skin::new(p.satin, rgb(RED));
    b.cuboid(white, Vec3::splat(-HALF), Vec3::splat(HALF));
    for k in 0..4 {
        let turn = k as f32 * FRAC_PI_2;
        let n = Vec3::new(turn.cos(), turn.sin(), 0.0);
        p.logo(b, &Frame::facing(n * HALF, turn), Logo::Square, 0.86);
        // Lamps along the edges, which find the box in the dark.
        let corner = Quat::from_rotation_z(turn) * Vec3::new(HALF, HALF, 0.0);
        let up = Vec3::Z * HALF;
        let lamp = p.lamp(Lamp::PanelYellow);
        b.tube(lamp, corner - up, corner + up, 0.05, 0.05, 8, true);
        let next = Quat::from_rotation_z(FRAC_PI_2) * corner;
        for v in [up, -up] {
            b.tube(lamp, corner + v, next + v, 0.05, 0.05, 8, false);
        }
    }
    let ribbon = Vec3::new(HALF + 0.01, 0.1, 0.0);
    let top = Vec3::Z * (HALF + 0.01);
    let across = Vec3::new(ribbon.y, ribbon.x, 0.0);
    for r in [ribbon, across] {
        b.cuboid(red, -r + top - Vec3::Z * 0.01, r + top);
    }
}

/// How full the charge of a slide is, up to the last level.
pub fn charge(bus: &Bus) -> f32 {
    if bus.slide == 0 {
        0.0
    } else {
        (bus.charge / LEVELS[2]).min(1.0)
    }
}
