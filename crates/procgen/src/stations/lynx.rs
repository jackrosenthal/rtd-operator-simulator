//! LYNX stations in the middle of East Colfax: a platform to the right of the
//! bus lane, under a white arch.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_render::{Light, Surface, kelvin};
use rtd_world::surface::{platform, ribbon};

use super::Stop;
use crate::kit::{Builder, Color, Frame, Rng, Skin, WHITE, rgb, skip};
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use crate::props::{Site, galvanized};

const NAVY: Color = rgb(0x2b2a5e);
const ORANGE: Color = rgb(0xe0602a);
const PANEL: Color = rgb(0xa9ada8);
const WALL: Color = rgb(0xc9cfd0);
const DARK: Color = rgb(0x25282b);

/// Height of the platform, and its end toward the crosswalk.
const TOP: f32 = platform::BUS as f32;
const AHEAD: f32 = 8.0;
/// The lanes for cars close around the platform over the last meters.
const WIDTH: f32 = 3.2;
const TAPER: f32 = 10.0;
/// The stop's position lies in the bus lane, this far from the platform.
const EDGE: f32 = 1.75;

/// Feet of the arch.
const ARCH: (f32, f32) = (1.6, -24.0);
/// End of the wall toward buses which arrive, and the way out behind, in meters
/// from the far end.
const NOSE: f32 = 5.4;
const GAP: (f32, f32) = (8.0, 9.4);
/// From the wall's end toward the crosswalk to the platform's.
const END: f32 = 4.4;
/// Poles with lamps, between the lengths of the pipe rail.
const POLES: [f32; 2] = [12.6, 15.9];

/// Half the thickness of the wall's top, and how far the foot leans out toward
/// cars.
const HALF: f32 = 0.13;
const LEAN: f32 = 0.1;

/// Stations with an arch.  Stops farther east share the naming, but keep their
/// curbside shelters, as does Broadway.
const OPEN: [&str; 7] = [
    "Pennsylvania",
    "Downing",
    "Franklin-Park",
    "Josephine-York",
    "Fillmore",
    "Madison",
    "Colorado",
];

fn serves(stop: &Stop) -> bool {
    let name = stop.name.strip_prefix("Colfax & ");
    name.and_then(|n| n.strip_suffix(" Station"))
        .is_some_and(|n| OPEN.contains(&n))
}

/// Local axes: `x` along the bus's travel, `y` toward the bus lane from the
/// platform's edge, and `z` above the street.
struct Place {
    o: Vec3,
    x: Vec3,
    y: Vec3,
    /// End of the platform away from the crosswalk.
    behind: f32,
}

impl Place {
    fn width(&self, x: f32) -> f32 {
        let d = (x - self.behind).min(AHEAD - x);
        WIDTH * (d / TAPER).clamp(0.0, 1.0)
    }

    /// Middle of the wall toward car traffic.
    fn wall(&self, x: f32) -> f32 {
        0.45 - self.width(x).max(1.4)
    }

    /// Position and height above the platform of a point on the arch, which
    /// crosses the platform on the way back from the crosswalk at `t` = 0.
    fn arch(&self, t: f32) -> (f32, f32, f32) {
        let (x0, x1) = ARCH;
        let a = PI * t;
        let x = (x0 + x1) / 2.0 + (x0 - x1) / 2.0 * a.cos();
        (x, -0.98 - 1.32 * t, 6.6 * a.sin().powf(0.85))
    }

    fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.o + self.x * x + self.y * y + Vec3::Z * z
    }

    /// Frame that faces against travel, i.e., toward an approaching driver.
    fn oncoming(&self, x: f32, y: f32, z: f32) -> Frame {
        Frame {
            o: self.at(x, y, z),
            r: -self.y,
            up: Vec3::Z,
            n: -self.x,
        }
    }

    /// Frame that faces the bus lane.
    fn lane(&self, x: f32, y: f32, z: f32) -> Frame {
        Frame {
            o: self.at(x, y, z),
            r: -self.x,
            up: Vec3::Z,
            n: self.y,
        }
    }
}

/// Stations whose stops lie in the tile.
pub(super) fn build(s: &mut Site) {
    let (service, tile) = (s.service, s.input.tile.id);
    let mut here: Vec<&Stop> = service
        .stops
        .values()
        .filter(|s| serves(s) && TileId::containing(s.pos.truncate().as_dvec2()) == tile)
        .collect();
    here.sort_by(|a, b| a.id.cmp(&b.id));
    for stop in here {
        let q = stop.pos.truncate();
        let Some(road) = s.streets.front(q, 25.0) else {
            continue;
        };
        let east = if stop.desc.ends_with("East") {
            1.0
        } else {
            -1.0
        };
        let t = road.dir * (road.dir.x * east).signum();
        if let Some(span) = extent(s, q, t) {
            station(s, stop, t, span);
        }
    }
}

/// Reach of the platform in the ground behind and ahead of the stop.
fn extent(s: &Site, q: Vec2, t: Vec2) -> Option<(f32, f32)> {
    s.input
        .roads
        .edges
        .iter()
        .filter(|e| ribbon::platform(e).is_some())
        .filter_map(|e| {
            let end = |p: &[f32; 3]| Vec2::new(p[0], p[1]) - q;
            let (a, b) = (end(e.points.first()?), end(e.points.last()?));
            let near = a.length().min(b.length()) < 60.0
                && t.perp_dot(a).abs().max(t.perp_dot(b).abs()) < 9.0;
            (near && (b - a).dot(t) > 0.0).then(|| (a.dot(t), b.dot(t)))
        })
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

fn station(s: &mut Site, stop: &Stop, t: Vec2, (from, to): (f32, f32)) {
    let edge = stop.pos.truncate() - t.perp() * EDGE + t * (to - AHEAD);
    // Raised platforms are part of the ground.
    let lane = stop.pos.truncate();
    let z = s.ground(lane, stop.pos.z);
    let place = Place {
        o: s.local(edge.extend(z)),
        x: t.extend(0.0),
        y: t.perp().extend(0.0),
        behind: from - to + AHEAD,
    };
    let lib = s.lib;
    let p = &lib.palette;
    let name = stop.name.trim_end_matches(" Station").to_owned();
    for fine in [true, false] {
        let b = if fine { &mut s.near } else { &mut s.far };
        platform(b, p, &place);
        barrier(b, p, &place, fine);
        arch(b, p, &place, fine);
        let [first, second] = POLES.map(|d| place.behind + d);
        for x in [first, second, AHEAD - 5.3, AHEAD - 7.9] {
            pole(b, p, &place, x);
        }
        for x in [first, AHEAD - 5.3] {
            blade(b, p, &place, x, &name, fine);
        }
        furniture(b, p, &place, &name, stop, fine);
    }
    for x in [-20.0, -14.0, -8.0, -2.0] {
        let at = place.at(x, -1.5, 3.1) + s.origin.as_vec3();
        s.light(Light::point(at.as_dvec3(), kelvin(4000.0), 320.0, 12.0));
    }
}

fn platform(b: &mut Builder, p: &Palette, f: &Place) {
    let deck = Skin::new(Surface::Sidewalk.into(), rgb(0xf4f1e8));
    let curb = Skin::new(Surface::Sidewalk.into(), rgb(0xd2cfc6));
    let brick = Skin::new(Surface::Pavers.into(), rgb(0xffb3aa));
    // Ramps lead up from both ends, where the ground has the height of a curb.
    let line = [
        (f.behind + 9.5, 0.152),
        (f.behind + 13.0, TOP),
        (AHEAD - TAPER, TOP),
        (AHEAD - 5.5, TOP),
        (AHEAD - END, 0.292),
        (AHEAD - 0.3, 0.152),
    ];
    for w in line.windows(2) {
        let ((a, za), (e, ze)) = (w[0], w[1]);
        let walled = e <= AHEAD - END;
        let back = |x: f32| {
            if walled {
                f.wall(x) + 0.05
            } else {
                -f.width(x)
            }
        };
        b.quad(
            deck,
            [
                f.at(a, back(a), za),
                f.at(e, back(e), ze),
                f.at(e, 0.0, ze),
                f.at(a, 0.0, za),
            ],
        );
        b.quad(
            curb,
            [
                f.at(e, 0.0, -0.3),
                f.at(a, 0.0, -0.3),
                f.at(a, 0.0, za),
                f.at(e, 0.0, ze),
            ],
        );
        b.quad(
            curb,
            [
                f.at(a, back(a), 0.0),
                f.at(e, back(e), 0.0),
                f.at(e, back(e), ze),
                f.at(a, back(a), za),
            ],
        );
        if za == TOP && ze == TOP {
            let z = TOP + 0.006;
            b.quad(
                brick,
                [
                    f.at(a, -0.75, z),
                    f.at(e, -0.75, z),
                    f.at(e, -0.12, z),
                    f.at(a, -0.12, z),
                ],
            );
            // Black strip which buses may rub against.
            let n = f.lane((a + e) / 2.0, 0.0, 0.0);
            let half = (e - a) / 2.0;
            let rubber = p.flat(rgb(0x17181a));
            b.bar(
                rubber,
                &n,
                -half,
                half,
                TOP - 0.1,
                TOP - 0.02,
                0.0,
                0.03,
                skip::BACK,
            );
        }
    }
    // Pad around the foot of the arch.
    let foot = f.arch(0.0);
    let q = Vec2::new(foot.0, foot.1);
    b.quad(
        brick,
        [(-0.45, -0.45), (0.45, -0.45), (0.45, 0.45), (-0.45, 0.45)]
            .map(|(x, y)| f.at(q.x + x, q.y + y, TOP + 0.012)),
    );
    // Red pad where riders may leave through the gap in the wall.
    let red = Skin::new(Surface::Plaster.into(), rgb(0xb8413c));
    let (a, e) = (f.behind + GAP.0, f.behind + GAP.1);
    let z = 0.158;
    let q = [
        f.at(a, 0.08 - f.width(a), z),
        f.at(e, 0.08 - f.width(e), z),
        f.at(e, -0.9, z),
        f.at(a, -0.9, z),
    ];
    b.quad(red, q);
    let g = Frame {
        o: f.at((a + e) / 2.0, 0.55 - f.width(e), z + 0.003),
        r: f.x,
        up: f.y,
        n: Vec3::Z,
    };
    let t = Text::new(Font::Sans, 0.15, WHITE).align(Align::Center);
    p.label_within(b, &g, "EXIT ONLY", &t, 1.0);
    p.label_within(b, &g.moved(0.0, 0.24, 0.0), "EMERGENCY", &t, 1.0);
}

/// Stretch of the concrete wall.  `line` lists the middle of the wall's top and
/// the top's height, with the outer face at the right.
struct Run<'a> {
    line: &'a [(f32, f32, f32)],
    /// Meters by which the foot reaches past the top at both ends.
    slant: [f32; 2],
    grooves: bool,
}

impl Run<'_> {
    /// Meters from the top down to each groove, the lowest first.
    const GROOVES: [f32; 5] = [0.54, 0.45, 0.33, 0.21, 0.12];
    const GROOVE: f32 = 0.035;
    const CHAMFER: f32 = 0.025;

    /// Offset toward the outer side and height of the cross section, up the
    /// outer face and down the inner one, and whether a groove's side follows.
    fn section(&self, h: f32) -> Vec<(f32, f32, bool)> {
        let face = |z: f32| HALF + LEAN * (1.0 - z / h);
        let mut out = vec![(face(0.0), 0.0, false)];
        if self.grooves {
            for d in Self::GROOVES {
                let (lo, hi) = (h - d - Self::GROOVE, h - d);
                out.extend([
                    (face(lo), lo, true),
                    (face(lo) - 0.03, lo + 0.006, true),
                    (face(hi) - 0.03, hi - 0.006, true),
                    (face(hi), hi, false),
                ]);
            }
        }
        let c = Self::CHAMFER;
        out.extend([
            (HALF, h - c, false),
            (HALF - c, h, false),
            (c - HALF, h, false),
            (-HALF, h - c, false),
            (-HALF, 0.0, false),
        ]);
        out
    }

    fn build(&self, b: &mut Builder, f: &Place) {
        let wall = Skin::new(Surface::Plaster.into(), WALL);
        let recess = wall.shaded(0.4);
        let n = self.line.len();
        let at = |i: usize| Vec2::new(self.line[i].0, self.line[i].1);
        let dir = |i: usize| (at(i + 1) - at(i)).normalize();
        let rings: Vec<Vec<Vec3>> = (0..n)
            .map(|i| {
                let (a, z) = (dir(i.saturating_sub(1)), dir(i.min(n - 2)));
                let side = |d: Vec2| Vec2::new(d.y, -d.x);
                let miter = (side(a) + side(z)) / (1.0 + a.dot(z));
                let h = self.line[i].2;
                let on = match i {
                    0 => -z * self.slant[0],
                    i if i == n - 1 => a * self.slant[1],
                    _ => Vec2::ZERO,
                };
                self.section(h)
                    .into_iter()
                    .map(|(o, z, _)| {
                        let q = at(i) + miter * o + on * (1.0 - z / h);
                        f.at(q.x, q.y, z)
                    })
                    .collect()
            })
            .collect();
        let kinds = self.section(1.0);
        // Round corners shade smoothly, and sharp ones stay sharp.
        let along = |segment: usize, other: usize| {
            let (d, e) = (dir(segment), dir(other));
            let d = if d.dot(e) > 0.75 { d + e } else { d };
            (f.at(d.x, d.y, 0.0) - f.at(0.0, 0.0, 0.0)).normalize()
        };
        let mut run = 0.0;
        for (i, w) in rings.windows(2).enumerate() {
            let ways = [along(i, i.saturating_sub(1)), along(i, (i + 1).min(n - 2))];
            let next = run + at(i).distance(at(i + 1));
            let mut rise = 0.0;
            for k in 0..kinds.len() - 1 {
                let skin = if kinds[k].2 { recess } else { wall };
                let top = rise + w[0][k].distance(w[0][k + 1]);
                let mut corner = |end: usize, row: usize, v: f32| {
                    let way = ways[end];
                    let out = way.cross(w[end][k + 1] - w[end][k]).normalize_or(Vec3::Z);
                    let uv = Vec2::new([run, next][end], v);
                    b.vertex(w[end][k + row], out, way.extend(1.0), uv, skin.color)
                };
                let v = [
                    corner(0, 0, rise),
                    corner(1, 0, rise),
                    corner(1, 1, top),
                    corner(0, 1, top),
                ];
                b.indices(skin.mat, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
                rise = top;
            }
            run = next;
        }
        for (ring, first) in [(&rings[0], true), (&rings[n - 1], false)] {
            let mut p = vec![ring[0]];
            p.extend(&ring[ring.len() - 5..]);
            if !first {
                p.reverse();
            }
            for i in 1..p.len() - 1 {
                b.tri(wall, [p[0], p[i], p[i + 1]]);
            }
        }
    }
}

/// Concrete wall between riders and car traffic, with a pipe rail and glass.
fn barrier(b: &mut Builder, p: &Palette, f: &Place, fine: bool) {
    let on = |x: f32, h: f32| (x, f.wall(x), h);
    let nose = f.behind + NOSE;
    // Blunt, with round corners.
    const INNER: f32 = -0.55;
    let half = (INNER - f.wall(nose + 0.7)) / 2.0;
    let steps = if fine { 12 } else { 4 };
    let mut around = vec![(nose + 1.5, INNER, 1.05)];
    around.extend((0..=steps).map(|i| {
        let (sin, cos) = (PI * i as f32 / steps as f32).sin_cos();
        let x = nose + 0.45 * (1.0 - sin.max(0.0).powf(0.7));
        let y = INNER - half + half * cos.signum() * cos.abs().powf(0.7);
        (x, y, 1.05)
    }));
    around.push(on(nose + 0.7, 1.05));
    let exit = [on(nose + 0.7, 1.05), on(f.behind + GAP.0 - 0.25, 1.05)];
    let (from, to) = (f.behind + GAP.1 + 0.25, AHEAD - TAPER);
    let main = [
        on(from, 0.98),
        on(f.behind + TAPER, 0.99),
        on(f.behind + 13.0, 1.05),
        on(to, 1.05),
    ];
    let ramp = [
        on(to, 1.05),
        on(AHEAD - 7.7, 1.05),
        on(AHEAD - 7.5, 0.9),
        on(AHEAD - END - 0.5, 0.86),
    ];
    for (line, slant, grooves) in [
        (&around[..], [0.0, 0.0], false),
        (&exit[..], [0.0, 0.25], true),
        (&main[..], [0.25, 0.0], true),
        (&ramp[..], [0.0, 0.5], false),
    ] {
        let grooves = grooves && fine;
        Run {
            line,
            slant,
            grooves,
        }
        .build(b, f);
    }
    if fine {
        // Joints lean, like the ends.
        let dark = p.flat(rgb(0x3c3f3d));
        let count = ((to - from) / 3.0).round();
        let steps = (1..count as u32).map(|i| from + (to - from) * i as f32 / count);
        for x in steps.chain([to, AHEAD - 6.3]) {
            let h = if x > AHEAD - 7.5 { 0.84 } else { 1.0 };
            let q = |x: f32, o: f32, z: f32| f.at(x, f.wall(x) + o, z);
            let (out, foot) = (-HALF - 0.004, -HALF - LEAN - 0.004);
            b.quad(
                dark,
                [
                    q(x, foot, 0.0),
                    q(x + 0.014, foot, 0.0),
                    q(x + 0.234, out - 0.004, h),
                    q(x + 0.22, out - 0.004, h),
                ],
            );
            b.quad(
                dark,
                [
                    q(x + 0.014, HALF + 0.004, 0.0),
                    q(x, HALF + 0.004, 0.0),
                    q(x + 0.22, HALF + 0.004, h),
                    q(x + 0.234, HALF + 0.004, h),
                ],
            );
        }
    }
    let white = p.painted(rgb(0xeceeed));
    let sides = if fine { 18 } else { 6 };
    let [first, second] = POLES.map(|d| f.behind + d);
    for (a, z) in [
        (f.behind + 10.4, first - 0.16),
        (first + 0.16, second - 0.16),
        (second + 0.16, f.behind + 17.0),
    ] {
        const RADIUS: f32 = 0.16;
        let z0 = 1.05 + 0.09 + RADIUS;
        let end = |x: f32| f.at(x, f.wall(x), z0);
        b.tube(white, end(a), end(z), RADIUS, RADIUS, sides, true);
        if fine {
            for x in [a + 0.3, z - 0.3] {
                for d in [-0.09, 0.09] {
                    let y = f.wall(x + d);
                    b.tube(
                        white,
                        f.at(x + d, y, 0.95),
                        f.at(x + d, y, z0 - 0.08),
                        0.05,
                        0.05,
                        8,
                        false,
                    );
                }
            }
        }
    }
    let mut x = f.behind + 17.6;
    while x < -0.4 {
        let g = f.lane(x, f.wall(x), 0.0);
        // Fins narrow toward the top.
        let corner = |u: f32, d: f32, v: f32| g.at(u, v, d);
        let q = |v: f32, d: f32| {
            [(-0.03, -0.11), (0.03, -0.11), (0.03, d), (-0.03, d)].map(|(u, d)| corner(u, d, v))
        };
        let (lo, hi) = (q(1.0, 0.09), q(2.65, -0.05));
        for i in 0..4 {
            let k = (i + 1) % 4;
            b.quad(white, [lo[k], lo[i], hi[i], hi[k]]);
        }
        b.quad(white, [hi[3], hi[2], hi[1], hi[0]]);
        if fine {
            b.rect(p.clear, &g, -1.05, -0.08, 1.12, 2.55, 0.0);
            // Frit in short dashes.
            let mut r = Rng::new((x * 7.0) as i64 as u64);
            for _ in 0..7 {
                let (u, v) = (r.range(-1.0, -0.3), r.range(1.2, 2.4));
                let k = p.sheeted(rgb(r.pick(&[0xf4f4f0, 0xf4f4f0, 0xe58a3a])));
                b.rect(k, &g, u, u + 0.16, v, v + 0.035, 0.004);
                b.rect(k, &g.flipped(), -u - 0.16, -u, v, v + 0.035, 0.004);
            }
        }
        x += 1.12;
    }
}

fn arch(b: &mut Builder, p: &Palette, f: &Place, fine: bool) {
    let white = p.painted(rgb(0xeff0ee));
    let sides = if fine { 16 } else { 6 };
    let n = if fine { 40 } else { 12 };
    let on = |t: f32| {
        let (x, y, z) = f.arch(t);
        f.at(x, y, TOP + z)
    };
    let path: Vec<Vec3> = (0..=n).map(|i| on(i as f32 / n as f32)).collect();
    if fine {
        // People and buses pass close to the feet.
        const FOOT: usize = 8;
        b.pipe(white, &path[..=FOOT], 0.27, 3 * sides);
        b.pipe(white, &path[FOOT - 1..=n - FOOT + 1], 0.27, sides);
        b.pipe(white, &path[n - FOOT..], 0.27, 3 * sides);
    } else {
        b.pipe(white, &path, 0.27, sides);
    }
    // Roof, higher toward the bus.
    let (r0, r1) = (-1.5, -19.5);
    let (front, back) = ((-0.1, 3.95), (-WIDTH - 0.1, 3.25));
    let along = |x: f32, k: f32, lift: f32| {
        f.at(
            x,
            front.0 + (back.0 - front.0) * k,
            front.1 + (back.1 - front.1) * k + lift,
        )
    };
    let edge = if fine { 8 } else { 4 };
    for k in [0.0, 1.0] {
        b.pipe(white, &[along(r0, k, 0.0), along(r1, k, 0.0)], 0.09, edge);
    }
    b.tube(
        white,
        along(r0 + 1.2, 1.0, -0.3),
        along(r1 - 1.2, 1.0, -0.3),
        0.17,
        0.17,
        sides,
        true,
    );
    let bays = 9;
    let step = (r1 - r0) / bays as f32;
    let mut rng = Rng::new(f.o.x.to_bits() as u64);
    let glass = [0xe0862a, 0xd8742a, 0xf0a63c, 0xe99a3a, 0xc8562c, 0xd9d6c8];
    for i in 0..=bays {
        let x = r0 + step * i as f32;
        b.pipe(
            white,
            &[along(x, 0.0, 0.0), along(x, 1.0, -0.05)],
            0.055,
            edge.min(6),
        );
        if i == bays {
            break;
        }
        b.pipe(
            white,
            &[
                along(x, (i % 2) as f32, -0.02),
                along(x + step, ((i + 1) % 2) as f32, -0.02),
            ],
            0.04,
            4,
        );
        let (m, k) = if fine { (4, 5) } else { (1, 1) };
        for j in 0..m {
            for l in 0..k {
                let (xa, xb) = (
                    x + step * j as f32 / m as f32,
                    x + step * (j + 1) as f32 / m as f32,
                );
                let (ka, kb) = (l as f32 / k as f32, (l + 1) as f32 / k as f32);
                let tint = rgb(if fine { rng.pick(&glass) } else { 0xc4683f });
                // Panes stand clear of the deck, and past its edge.
                let wide = |k: f32| k * 1.12 - 0.1;
                let q = [
                    along(xb, wide(ka), 0.34),
                    along(xa, wide(ka), 0.34),
                    along(xa, wide(kb), 0.34),
                    along(xb, wide(kb), 0.34),
                ];
                let [q0, q1, q2, q3] = q;
                b.quad(Skin::new(p.frosted, tint), [q1, q0, q3, q2]);
                b.quad(Skin::new(p.frosted, tint), q);
            }
        }
        let deck = |z| {
            [
                along(x + step, 0.0, z),
                along(x, 0.0, z),
                along(x, 1.0, z),
                along(x + step, 1.0, z),
            ]
        };
        b.quad(white, deck(0.06));
        let [d0, d1, d2, d3] = deck(0.03);
        b.quad(white, [d1, d0, d3, d2]);
        let lamp = p.lamp(Lamp::Ceiling);
        let c = |dx: f32, k: f32| along(x + step / 2.0 + dx, k, -0.06);
        b.quad(
            lamp,
            [c(-0.45, 0.42), c(0.45, 0.42), c(0.45, 0.45), c(-0.45, 0.45)],
        );
        b.quad(
            lamp,
            [c(0.45, 0.42), c(-0.45, 0.42), c(-0.45, 0.45), c(0.45, 0.45)],
        );
    }
    for x in [r0 - 1.5, (r0 + r1) / 2.0, r1 + 1.5] {
        b.tube(
            white,
            f.at(x, f.wall(x) + 0.2, TOP),
            along(x, 0.93, -0.1),
            0.08,
            0.07,
            sides.min(10),
            false,
        );
    }
    if fine {
        // Cables hang the roof from the arch.
        for i in 1..bays * 2 {
            let x = r0 + step * i as f32 / 2.0;
            let (x0, x1) = ARCH;
            let t = ((2.0 * x - x0 - x1) / (x0 - x1)).clamp(-1.0, 1.0).acos() / PI;
            b.tube(p.steel, on(t), along(x, 0.5, 0.1), 0.012, 0.012, 4, false);
        }
    }
}

/// White pole on the wall, with a lamp.
fn pole(b: &mut Builder, p: &Palette, f: &Place, x: f32) {
    let white = p.painted(rgb(0xeceeed));
    let g = f.oncoming(x, f.wall(x), 0.0);
    let foot = if x > AHEAD - 7.6 { 0.86 } else { 1.05 };
    b.bar(
        white,
        &g,
        -0.12,
        0.12,
        foot - 0.1,
        foot + 0.05,
        -0.12,
        0.12,
        skip::BOTTOM,
    );
    b.bar(white, &g, -0.06, 0.06, foot, 5.6, -0.08, 0.08, skip::BOTTOM);
    // Lamp arm that tapers toward the lane.
    let arm = [
        g.at(0.06, 5.35, 0.0),
        g.at(0.06, 5.62, 0.0),
        g.at(-1.55, 5.82, 0.0),
    ];
    for d in [0.06, -0.06] {
        let q = arm.map(|v| v + g.n * d);
        b.tri(
            white,
            if d > 0.0 {
                [q[1], q[2], q[0]]
            } else {
                [q[0], q[2], q[1]]
            },
        );
    }
    let lamp = p.lamp(Lamp::Street);
    b.quad(
        lamp,
        [
            g.at(-0.3, 5.42, 0.05),
            g.at(-1.2, 5.7, 0.05),
            g.at(-1.2, 5.7, -0.05),
            g.at(-0.3, 5.42, -0.05),
        ],
    );
}

/// Tilted panel with the station's name, on a pole.
fn blade(b: &mut Builder, p: &Palette, f: &Place, x: f32, name: &str, fine: bool) {
    let y = f.wall(x);
    let g = f.oncoming(x, y, 0.0);
    let (u0, u1) = (-0.98, -0.1);
    let v0 = 3.05;
    for g in [
        g,
        Frame {
            r: -g.r,
            n: -g.n,
            ..g
        },
    ] {
        let sign = if g.n == f.oncoming(x, y, 0.0).n {
            1.0
        } else {
            -1.0
        };
        let (u0, u1) = if sign > 0.0 { (u0, u1) } else { (-u1, -u0) };
        let slant: f32 = 0.16 * sign;
        // The bottom and the top slope.
        b.quad(
            p.painted(PANEL),
            [
                g.at(u0, v0 + slant.max(0.0), 0.05),
                g.at(u1, v0 + (-slant).max(0.0), 0.05),
                g.at(u1, v0 + 1.95 + (-slant).max(0.0), 0.05),
                g.at(u0, v0 + 1.95 + slant.max(0.0), 0.05),
            ],
        );
        if !fine {
            continue;
        }
        let h = g.moved((u0 + u1) / 2.0, v0, 0.053);
        lynx(b, p, &h.moved(0.0, 1.22, 0.0), 0.66);
        let t = Text::new(Font::Black, 0.2, NAVY)
            .align(Align::Left)
            .oblique();
        let w = p.label_within(b, &h.moved(-0.37, 0.92, 0.0), "LYN", &t, 0.5);
        let t = Text { color: ORANGE, ..t };
        p.label_within(b, &h.moved(-0.37 + w, 0.92, 0.0), "X", &t, 0.2);
        b.rect(p.sheeted(ORANGE), &h, -0.2, 0.39, 0.815, 0.83, 0.0);
        b.rect(p.sheeted(rgb(0x2f8f9a)), &h, -0.34, 0.36, 0.765, 0.78, 0.0);
        let t = Text::new(Font::Sans, 0.095, NAVY).align(Align::Center);
        let cross = name.trim_start_matches("Colfax & ");
        p.label(b, &h.moved(0.0, 0.62, 0.0), "Colfax &", &t);
        p.label_within(b, &h.moved(0.0, 0.48, 0.0), cross, &t, 0.76);
        p.logo(b, &h.moved(0.22, 0.27, 0.0), Logo::White, 0.07);
    }
}

/// Leaping cat, `w` meters wide, centered on the frame's origin.
fn lynx(b: &mut Builder, p: &Palette, f: &Frame, w: f32) {
    let ink = p.sheeted(NAVY);
    // Head with tufted ears, chest, back, haunch, tail, and legs.
    let shapes: [&[(f32, f32)]; 7] = [
        &[
            (0.04, 0.24),
            (0.2, 0.2),
            (0.33, 0.27),
            (0.3, 0.42),
            (0.17, 0.46),
            (0.05, 0.4),
        ],
        &[(0.06, 0.38), (0.14, 0.44), (0.05, 0.62)],
        &[(0.2, 0.44), (0.29, 0.41), (0.29, 0.6)],
        &[
            (-0.36, 0.1),
            (-0.18, 0.02),
            (0.1, 0.12),
            (0.2, 0.22),
            (0.08, 0.36),
            (-0.12, 0.3),
            (-0.32, 0.26),
        ],
        &[(-0.36, 0.1), (-0.32, 0.26), (-0.43, 0.32), (-0.5, 0.24)],
        &[
            (0.02, 0.1),
            (0.18, 0.2),
            (0.4, 0.1),
            (0.46, 0.03),
            (0.36, 0.02),
        ],
        &[
            (-0.36, 0.12),
            (-0.16, 0.04),
            (-0.2, -0.08),
            (-0.44, -0.14),
            (-0.5, -0.09),
            (-0.3, -0.02),
        ],
    ];
    for s in shapes {
        for i in 1..s.len() - 1 {
            let q = [s[0], s[i], s[i + 1]].map(|(x, y)| f.at(x * w, y * w, 0.0));
            b.tri(ink, q);
        }
    }
    for x in [0.13, 0.25] {
        b.rect(
            p.sheeted(PANEL),
            f,
            x * w - 0.012,
            x * w + 0.012,
            0.33 * w,
            0.35 * w,
            0.002,
        );
    }
}

fn furniture(b: &mut Builder, p: &Palette, f: &Place, name: &str, stop: &Stop, fine: bool) {
    let orange = p.painted(rgb(0xd9631f));
    for x in [-13.5, -10.8] {
        let g = f.lane(x, f.wall(x) + 0.5, TOP);
        b.bar(orange, &g, -0.95, 0.95, 0.38, 0.47, -0.05, 0.42, 0);
        for u in [-0.95f32, -0.02, 0.91] {
            b.bar(orange, &g, u, u + 0.04, 0.0, 0.38, -0.05, 0.42, skip::CAPS);
        }
    }
    // Help column with a blue light.
    let g = f.oncoming(-0.2, f.wall(-0.2) + 0.45, TOP);
    b.bar(
        p.painted(DARK),
        &g,
        -0.14,
        0.14,
        0.0,
        2.35,
        -0.14,
        0.14,
        skip::BOTTOM,
    );
    b.sphere(p.lamp(Lamp::PanelBlue), g.at(0.0, 2.42, 0.0), 0.09, 10);
    cabinets(b, p, f, fine);
    b.tube(
        p.painted(rgb(0xe4e5e2)),
        f.at(0.4, f.wall(0.4) + 0.5, TOP),
        f.at(0.4, f.wall(0.4) + 0.5, TOP + 0.95),
        0.26,
        0.26,
        14,
        true,
    );
    // Keep-right sign over a striped marker, behind the end of the wall.
    let n = f.oncoming(f.behind + NOSE + 0.45, -1.0, 1.0);
    b.tube(
        galvanized(),
        n.at(0.0, -0.85, 0.0),
        n.at(0.0, 2.55, 0.0),
        0.03,
        0.03,
        6,
        true,
    );
    b.rect(p.sheeted(rgb(0x17181a)), &n, -0.15, 0.15, 0.2, 1.1, 0.04);
    for i in 0..6 {
        let v = 0.2 + i as f32 * 0.15;
        // Stripes slope down toward the side where traffic passes.
        b.quad(
            p.sheeted(rgb(0xf3b31c)),
            [
                n.at(-0.15, (v + 0.15).min(1.1), 0.043),
                n.at(0.15, v, 0.043),
                n.at(0.15, v + 0.075, 0.043),
                n.at(-0.15, (v + 0.225).min(1.1), 0.043),
            ],
        );
    }
    b.rect(p.sheeted(rgb(0x17181a)), &n, -0.31, 0.31, 1.75, 2.52, 0.04);
    b.rect(p.sheeted(WHITE), &n, -0.295, 0.295, 1.765, 2.505, 0.043);
    let ink = p.sheeted(rgb(0x17181a));
    b.rect(ink, &n, -0.2, -0.06, 2.2, 2.42, 0.045);
    b.tri(
        ink,
        [
            n.at(-0.2, 2.2, 0.045),
            n.at(-0.13, 2.06, 0.045),
            n.at(-0.06, 2.2, 0.045),
        ],
    );
    b.quad(
        ink,
        [
            n.at(-0.1, 1.82, 0.045),
            n.at(0.0, 1.82, 0.045),
            n.at(0.16, 2.1, 0.045),
            n.at(0.07, 2.13, 0.045),
        ],
    );
    b.rect(ink, &n, 0.07, 0.16, 2.1, 2.28, 0.045);
    b.tri(
        ink,
        [
            n.at(0.0, 2.27, 0.045),
            n.at(0.23, 2.27, 0.045),
            n.at(0.115, 2.45, 0.045),
        ],
    );
    if !fine {
        return;
    }
    for g in [g, g.flipped()] {
        let t = Text::new(Font::Sans, 0.1, WHITE);
        for (i, c) in "EMERGENCY".chars().enumerate() {
            let v = 1.98 - i as f32 * 0.13;
            p.label(b, &g.moved(-0.05, v, 0.143), &c.to_string(), &t);
        }
    }
    // The name reads down a panel beside the arch.
    let q = f.oncoming(-22.8, f.wall(-22.8) + 0.35, TOP);
    b.bar(p.painted(PANEL), &q, -0.2, 0.2, 0.7, 3.4, -0.04, 0.04, 0);
    for g in [q, q.flipped()] {
        let v = Frame {
            o: g.at(-0.06, 3.3, 0.043),
            r: -g.up,
            up: g.r,
            n: g.n,
        };
        let t = Text::new(Font::Sans, 0.2, NAVY).align(Align::Left);
        p.label_within(b, &v, name, &t, 2.5);
    }
    // Next bus, below the roof.
    let h = f.oncoming(-6.0, -1.6, 2.95);
    b.bar(p.painted(DARK), &h, -0.75, 0.75, 0.0, 0.32, -0.08, 0.08, 0);
    let t = Text::new(Font::Highway, 0.13, rgb(0xffa21e))
        .align(Align::Left)
        .ink(Ink::Lit);
    for g in [h, h.flipped()] {
        if let Some(c) = stop.routes.first() {
            let line = format!("{} {}", c.route, super::stops::title(&c.headsign));
            p.label_within(b, &g.moved(-0.68, 0.1, 0.083), &line, &t, 0.84);
        }
        p.label(
            b,
            &g.moved(0.68, 0.1, 0.083),
            "7 min",
            &t.align(Align::Right),
        );
    }
    // Map case on the wall.
    let m = f.lane(-17.0, f.wall(-17.0) + 0.17, TOP);
    b.bar(
        p.painted(PANEL),
        &m,
        -0.55,
        0.55,
        0.75,
        2.25,
        -0.03,
        0.03,
        0,
    );
    let t = Text::new(Font::Nova, 0.09, NAVY).align(Align::Left);
    p.label_within(b, &m.moved(-0.48, 2.08, 0.033), name, &t, 0.95);
    b.rect(p.sheeted(rgb(0xb98a5a)), &m, -0.45, 0.42, 1.74, 1.75, 0.033);
    for i in 0..9 {
        let u = -0.42 + i as f32 * 0.1;
        b.rect(p.sheeted(NAVY), &m, u, u + 0.008, 1.62, 1.9, 0.034);
    }
    b.rect(p.sheeted(rgb(0xeef0f0)), &m, -0.5, 0.2, 0.8, 1.45, 0.033);
    b.rect(p.sheeted(NAVY), &m, 0.22, 0.5, 0.8, 1.45, 0.033);
}

/// Steel cabinets for the station's equipment, beside the way out.
fn cabinets(b: &mut Builder, p: &Palette, f: &Place, fine: bool) {
    // Bare aluminum, too dull to mirror the street.
    let steel = Skin::new(Surface::MetalPainted.into(), rgb(0xe8ebec));
    let base = Skin::new(Surface::Plaster.into(), WALL);
    let dark = p.flat(rgb(0x4a4d4f));
    let c = f.oncoming(f.behind + 11.0, -1.95, 0.1);
    for (u0, u1, height, deep) in [(-0.42, 0.42, 1.95, 0.35), (-0.96, -0.47, 1.15, 0.3)] {
        b.bar(
            base,
            &c,
            u0 - 0.05,
            u1 + 0.05,
            0.0,
            0.2,
            -deep - 0.05,
            deep + 0.05,
            skip::BOTTOM,
        );
        b.bar(
            steel,
            &c,
            u0,
            u1,
            0.2,
            height,
            -deep,
            deep,
            skip::BOTTOM | skip::TOP,
        );
        // The cap reaches past the doors, and sheds rain to the back.
        let lid = |v: f32, d: f32| [c.at(u0 - 0.02, v, d), c.at(u1 + 0.02, v, d)];
        let (front, back) = (deep + 0.03, -deep - 0.02);
        let ([a, z], [e, g]) = (lid(height + 0.05, front), lid(height, back));
        let ([la, lz], [le, lg]) = (lid(height - 0.02, front), lid(height - 0.02, back));
        b.quad(steel, [a, z, g, e]);
        b.quad(steel, [la, lz, z, a]);
        b.quad(steel, [lg, le, e, g]);
        b.quad(steel, [le, la, a, e]);
        b.quad(steel, [lz, lg, g, z]);
        if !fine {
            continue;
        }
        let d = deep + 0.004;
        let (l, r, lo, hi) = (u0 + 0.04, u1 - 0.04, 0.26, height - 0.08);
        for (a, z, v, w) in [
            (l, r, lo, lo + 0.008),
            (l, r, hi, hi + 0.008),
            (l, l + 0.008, lo, hi),
            (r, r + 0.008, lo, hi),
            (l + 0.05, l + 0.08, 0.5 * height, 0.5 * height + 0.17),
        ] {
            b.rect(dark, &c, a, z, v, w, d);
        }
        // Louvers catch the light above their shadows.
        for k in 0..18 {
            let u = l + 0.07 + (k % 2) as f32 * 0.17;
            let v = lo + 0.08 + (k / 2) as f32 * 0.036;
            b.rect(steel.shaded(1.25), &c, u, u + 0.14, v + 0.01, v + 0.024, d);
            b.rect(dark, &c, u, u + 0.14, v, v + 0.01, d);
        }
    }
}
