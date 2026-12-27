//! LYNX stations in the middle of East Colfax: a platform to the right of the
//! bus lane, under a white arch.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::EdgeIx;
use rtd_render::{Light, Surface, kelvin};
use rtd_world::surface::platform::{self, Span};
use rtd_world::surface::ribbon;

use super::Stop;
use crate::kit::{self, Builder, Color, Frame, Rng, Skin, WHITE, rgb, shade, skip};
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use crate::props::{Site, galvanized};

const NAVY: Color = rgb(0x2b2a5e);
const ORANGE: Color = rgb(0xe0602a);
const PANEL: Color = rgb(0xa9ada8);
const RUST: Color = rgb(0x8a5a4a);
const DARK: Color = rgb(0x25282b);

/// Height of the platform.
const TOP: f32 = platform::BUS as f32;
/// Meters of pavement between the bus lane or the other lanes and the curb.
const INSET: f32 = 0.3;

/// Feet of the arch.
const ARCH: (f32, f32) = (1.6, -21.4);
/// Ends of the roof.
const ROOF: (f32, f32) = (0.5, -16.0);
/// Where the ramp to the crosswalk meets the edge which buses stop at.
const NOTCH: f32 = 0.3;
/// The way out behind the wall's nose, in meters from the nose.
const GAP: (f32, f32) = (2.6, 4.0);
/// End of the glass away from the crosswalk.
const GLASS: f32 = -20.3;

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
    span: Span,
    /// Ends of the platform away from the crosswalk and beside the crosswalk.
    behind: f32,
    ahead: f32,
    /// Meters between the bus lane and the other lanes, and the street's height,
    /// at each meter from `behind`.
    rows: Vec<(f32, f32)>,
    /// End of the wall toward the crosswalk.
    end: f32,
    /// Whether the wall steps down at the ramp.
    step: bool,
}

impl Place {
    fn row(&self, x: f32) -> (f32, f32) {
        let last = self.rows.len() - 1;
        let s = (x - self.behind).clamp(0.0, last as f32);
        let i = (s as usize).min(last - 1);
        let (a, b, t) = (self.rows[i], self.rows[i + 1], s - i as f32);
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    }

    /// The curb beside car traffic.
    fn curb(&self, x: f32) -> f32 {
        INSET - self.row(x).0
    }

    /// Middle of the wall toward car traffic.
    fn wall(&self, x: f32) -> f32 {
        0.53 - 0.89 * self.row(x).0.max(1.6)
    }

    /// Height of the wall's top.
    fn crest(&self, x: f32) -> f32 {
        let joint = self.joint();
        if x > joint {
            let t = (x - joint) / (self.end - joint).max(1.0);
            return if self.step { 0.9 } else { 1.05 } - 0.06 * t.min(1.0);
        }
        let t = (x - self.nose() - GAP.1) / 3.5;
        0.98 + 0.07 * t.clamp(0.0, 1.0)
    }

    fn nose(&self) -> f32 {
        self.behind + self.span.nose as f32
    }

    /// Where the wall beside the ramp to the crosswalk begins.
    fn joint(&self) -> f32 {
        (ARCH.0 + 1.7).min(self.end - 1.0)
    }

    /// Height of the platform's top.
    fn top(&self, x: f32) -> f32 {
        self.span.top(f64::from(x - self.behind)) as f32 + 0.004
    }

    /// Position and height above the platform of a point on the arch, which
    /// crosses the platform on the way back from the crosswalk at `t` = 0.
    fn arch(&self, t: f32) -> (f32, f32, f32) {
        let (x0, x1) = ARCH;
        let a = PI * t;
        let x = (x0 + x1) / 2.0 + (x0 - x1) / 2.0 * a.cos();
        let deep = -self.wall(ROOF.1 / 2.0) - HALF;
        (x, -deep * (0.45 + 0.42 * t), 6.6 * a.sin().powf(0.85))
    }

    fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.o + self.x * x + self.y * y + Vec3::Z * (z + self.row(x).1)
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
        let near = s.input.roads.edges.iter().enumerate().find(|(_, e)| {
            let along = |p: &[f32; 3]| (Vec2::new(p[0], p[1]) - q).dot(t);
            let aside = |p: &[f32; 3]| t.perp_dot(Vec2::new(p[0], p[1]) - q).abs();
            let Some((a, b)) = e.points.first().zip(e.points.last()) else {
                return false;
            };
            ribbon::platform(e).is_some()
                && along(a) < along(b)
                && along(a) < 30.0
                && along(b) > -60.0
                && aside(a).max(aside(b)) < 9.0
        });
        if let Some(span) = near.and_then(|(i, _)| Span::new(s.input.roads, EdgeIx(i as u32))) {
            station(s, stop, span);
        }
    }
}

fn station(s: &mut Site, stop: &Stop, span: Span) {
    let roads = s.input.roads;
    let from = span.nose + 1.0;
    let to = span.length - 0.5;
    let ends = [from, to].map(|at| span.edge(roads, at));
    let [Some(a), Some(b)] = ends else {
        return;
    };
    let t = (b - a).normalize_or_zero();
    let ahead = span.ramp + f64::from(ARCH.0);
    let behind = ahead - span.length;
    let o = b.truncate() - t.truncate().normalize_or_zero() * (to + behind);
    let z = f64::from(s.ground(stop.pos.truncate(), stop.pos.z));
    let at = (stop.pos.truncate().as_dvec2() - o).dot(t.truncate()) - behind;
    let line = span.edge(roads, at).map_or(z, |p| p.z);
    let rows: Vec<(f32, f32)> = (0..=span.length.ceil() as u32)
        .map(|i| {
            let at = f64::from(i).min(span.length);
            let rise = span.edge(roads, at).map_or(0.0, |p| p.z - line);
            (span.width(roads, at) as f32, rise as f32)
        })
        .collect();
    let along = t.truncate().normalize_or_zero().as_vec2();
    let mut place = Place {
        o: (o.extend(z) - s.origin).as_vec3(),
        x: along.extend(0.0),
        y: along.perp().extend(0.0),
        span,
        behind: behind as f32,
        ahead: ahead as f32,
        rows,
        end: ahead as f32 - 2.3,
        step: stop.name.contains("Fillmore"),
    };
    // Where the other lanes close in, the wall ends sooner.
    while place.row(place.end).0 < 2.2 && place.end > ARCH.0 - 1.0 {
        place.end -= 0.2;
    }
    let lib = s.lib;
    let p = &lib.palette;
    let name = stop.name.trim_end_matches(" Station").replace('-', "/");
    let rails = rails(&place);
    let (far, near) = (
        (place.ahead - 2.6 - 0.16 * place.span.ramp as f32).min(place.end - 0.7),
        place.joint() - 0.7,
    );
    for fine in [true, false] {
        let b = if fine { &mut s.near } else { &mut s.far };
        platform(b, p, &place);
        barrier(b, p, &place, &rails, fine);
        arch(b, p, &place, &name, fine);
        let poles = rails.iter().map(|r| r.1 + 0.16);
        for x in poles.chain([near, far]) {
            pole(b, p, &place, x);
        }
        for x in [rails[0].1 + 0.16, far] {
            blade(b, p, &place, x, &name, fine);
        }
        rules(b, p, &place, near, fine);
        furniture(b, p, &place, &name, stop, fine);
    }
    for x in [-14.0, -10.0, -6.0, -2.0] {
        let at = place.at(x, -1.5, 3.1) + s.origin.as_vec3();
        s.light(Light::point(at.as_dvec3(), kelvin(4000.0), 320.0, 12.0));
    }
}

/// Both ends of each length of the pipe rail.
fn rails(f: &Place) -> Vec<(f32, f32)> {
    let from = (f.nose() + GAP.1 + 0.6).min(GLASS - 1.5);
    let count = ((GLASS - from) / 5.5).round().clamp(1.0, 3.0);
    let step = (GLASS - from) / count;
    (0..count as u32)
        .map(|i| from + step * i as f32)
        .map(|x| (x, x + step - 0.32))
        .collect()
}

/// Splits a stretch where the platform bends, and at least every 3 m.
fn stretch(f: &Place, from: f32, to: f32) -> Vec<f32> {
    let mut out = vec![from, to];
    let bends = f.span.bends().map(|s| f.behind + s as f32);
    out.extend(bends.into_iter().chain([NOTCH]));
    out.retain(|x| (from..=to).contains(x));
    out.sort_by(f32::total_cmp);
    out.dedup_by(|a, b| *a - *b < 0.05);
    let mut fine = vec![out[0]];
    for w in out.windows(2) {
        let n = ((w[1] - w[0]) / 3.0).ceil();
        fine.extend((1..=n as u32).map(|i| w[0] + (w[1] - w[0]) * i as f32 / n));
    }
    fine
}

fn platform(b: &mut Builder, p: &Palette, f: &Place) {
    let deck = Skin::new(Surface::Sidewalk.into(), rgb(0xf4f1e8));
    let brick = Skin::new(Surface::Pavers.into(), rgb(0xffb3aa));
    let edge = Skin::new(Surface::ConcreteWall.into(), [0xf2, 0xee, 0xe6, kit::CURB]);
    let dark = p.flat(rgb(0x3c3d3a));
    // The foot of the ramp lies level with the crosswalk.
    let last = f.ahead - 0.3;
    let blunt = f.row(f.ahead - 2.0).0 > 2.2;
    let foot = f.ahead - 2.0;
    let top = |x: f32| {
        let t = ((x - foot) / (last - foot)).clamp(0.0, 1.0);
        f.top(x) - if blunt { 0.13 * t } else { 0.0 }
    };
    let up = f.behind + f.span.bends()[0] as f32;
    // Buses stop at a face behind the line of the ramp's.
    let face = |x: f32| if x < NOTCH { -0.06 } else { 0.0 };
    let mut xs = stretch(f, up, last);
    xs.extend([f.end, foot]);
    xs.sort_by(f32::total_cmp);
    for w in xs.windows(2).filter(|w| w[1] - w[0] > 0.01) {
        let (a, e) = (w[0], w[1]);
        let m = (a + e) / 2.0;
        let (za, ze) = (top(a), top(e));
        let y = face(m);
        let walled = m < f.end;
        let back = |x: f32| {
            if walled {
                f.wall(x) + 0.05
            } else {
                f.curb(x).min(-0.2)
            }
        };
        b.quad(
            deck,
            [
                f.at(a, back(a), za),
                f.at(e, back(e), ze),
                f.at(e, y, ze),
                f.at(a, y, za),
            ],
        );
        let corner = |b: &mut Builder, x: f32, z: f32, top: f32| {
            let uv = Vec2::new(x - f.behind, z - top);
            b.vertex(f.at(x, y, z), f.y, f.x.extend(-1.0), uv, edge.color)
        };
        let v = [
            corner(b, e, -0.1, ze),
            corner(b, a, -0.1, za),
            corner(b, a, za, za),
            corner(b, e, ze, ze),
        ];
        b.indices(edge.mat, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
        if !walled {
            b.quad(
                edge.bare(),
                [
                    f.at(a, back(a), -0.1),
                    f.at(e, back(e), -0.1),
                    f.at(e, back(e), ze),
                    f.at(a, back(a), za),
                ],
            );
        } else {
            // Sealant at the foot of the wall.
            let (ya, ye) = (f.wall(a) + HALF, f.wall(e) + HALF);
            b.quad(
                dark,
                [
                    f.at(a, ya, za + 0.003),
                    f.at(e, ye, ze + 0.003),
                    f.at(e, ye + 0.02, ze + 0.003),
                    f.at(a, ya + 0.02, za + 0.003),
                ],
            );
        }
        if za < TOP || ze < TOP || m > NOTCH {
            continue;
        }
        let strip = |x: f32, y: f32| f.at(x, y, TOP + 0.01);
        b.quad(
            brick,
            [
                strip(a, -0.8),
                strip(e, -0.8),
                strip(e, -0.22),
                strip(a, -0.22),
            ],
        );
        // Rubber which buses may rub against.
        let rubber = p.flat(rgb(0x17181a));
        let (low, high, out) = (0.03, 0.14, y + 0.05);
        b.quad(
            rubber,
            [
                f.at(e, out, low),
                f.at(a, out, low),
                f.at(a, out, high),
                f.at(e, out, high),
            ],
        );
        b.quad(
            rubber,
            [
                f.at(a, y, high),
                f.at(e, y, high),
                f.at(e, out, high),
                f.at(a, out, high),
            ],
        );
    }
    // Ends of the faces, which look back along the platform.
    for (x, inner, outer, z) in [(up, -0.5, -0.06, top(up)), (NOTCH, -0.06, 0.0, top(NOTCH))] {
        b.quad(
            edge.bare(),
            [
                f.at(x, outer, -0.1),
                f.at(x, inner, -0.1),
                f.at(x, inner, z),
                f.at(x, outer, z),
            ],
        );
    }
    let rust = p.flat(RUST);
    // Pad around the foot of the arch.
    let foot = f.arch(0.0);
    b.quad(
        rust,
        [(-0.6, -0.45), (0.6, -0.45), (0.6, 0.45), (-0.6, 0.45)]
            .map(|(x, y)| f.at(foot.0 + x, foot.1 + y, top(foot.0 + x) + 0.008)),
    );
    if blunt {
        // Warning plates before the crosswalk.
        let (a, e) = (last - 0.85, last - 0.25);
        let plates = Skin::new(Surface::TactilePaving.into(), rgb(0xa073ff));
        b.quad(
            plates,
            [
                f.at(a, f.curb(a) + 0.2, top(a) + 0.008),
                f.at(e, f.curb(e) + 0.2, top(e) + 0.008),
                f.at(e, -0.15, top(e) + 0.008),
                f.at(a, -0.15, top(a) + 0.008),
            ],
        );
        let sign = f.oncoming(last - 1.2, f.wall(f.end) - 0.05, 1.0);
        keep_right(b, p, &sign.flipped());
    }
    // Red pad where riders may leave through the gap in the wall.
    let red = Skin::new(Surface::Plaster.into(), rgb(0xb8413c));
    let (a, e) = (f.nose() + GAP.0, f.nose() + GAP.1);
    let z = 0.165;
    let inner = |x: f32| (f.wall(x) + 1.6).min(-INSET - 0.2);
    let outer = |x: f32| f.curb(x) + 0.2;
    b.quad(
        red,
        [
            f.at(a, outer(a), z),
            f.at(e, outer(e), z),
            f.at(e, inner(e), z),
            f.at(a, inner(a), z),
        ],
    );
    let g = Frame {
        o: f.at((a + e) / 2.0, outer(e) + 0.4, z + 0.003),
        r: f.x,
        up: f.y,
        n: Vec3::Z,
    };
    let t = Text::new(Font::Sans, 0.15, WHITE).align(Align::Center);
    p.label_within(b, &g, "EXIT ONLY", &t, 1.0);
    p.label_within(b, &g.moved(0.0, 0.24, 0.0), "EMERGENCY", &t, 1.0);
}

/// Point of the wall's cross section: meters toward the outer side, the height,
/// and the shade of the paint.
struct Point {
    out: f32,
    z: f32,
    tone: f32,
    /// Whether the side of a groove follows.
    recess: bool,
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

    /// Points of the cross section, up the outer face and down the inner one to
    /// the platform at `floor`.
    fn section(&self, h: f32, floor: f32) -> Vec<Point> {
        let face = |z: f32| HALF + LEAN * (1.0 - z / h);
        let point = |out: f32, z: f32| Point {
            out,
            z,
            tone: 1.0,
            recess: false,
        };
        let deep = |out: f32, z: f32| Point {
            recess: true,
            ..point(out, z)
        };
        // Water stands at the foot, just above the curb.
        let damp = |z: f32| Point {
            tone: 0.55,
            ..point(face(z), z)
        };
        let mut all = vec![damp(0.0), damp(0.17), point(face(0.21), 0.21)];
        if self.grooves {
            for d in Self::GROOVES {
                let (lo, hi) = (h - d - Self::GROOVE, h - d);
                all.extend([
                    deep(face(lo), lo),
                    deep(face(lo) - 0.03, lo + 0.006),
                    deep(face(hi) - 0.03, hi - 0.006),
                    point(face(hi), hi),
                ]);
            }
        }
        let c = Self::CHAMFER;
        all.extend([
            point(HALF, h - c),
            point(HALF - c, h),
            point(c - HALF, h),
            point(-HALF, h - c),
        ]);
        if self.grooves {
            all.extend([
                deep(-HALF, h - 0.1),
                deep(0.014 - HALF, h - 0.104),
                deep(0.014 - HALF, h - 0.114),
                point(-HALF, h - 0.118),
            ]);
        }
        // Shoes and mops leave a dark band above the platform.
        all.extend([
            point(-HALF, floor + 0.13),
            Point {
                tone: 0.72,
                ..point(-HALF, floor + 0.05)
            },
            Point {
                tone: 0.5,
                ..point(-HALF, 0.0)
            },
        ]);
        all
    }

    fn build(&self, b: &mut Builder, p: &Palette, f: &Place) {
        let wall = Skin::new(p.station, WHITE);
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
                self.section(h, f.top(self.line[i].0))
                    .into_iter()
                    .map(|c| {
                        let q = at(i) + miter * c.out + on * (1.0 - c.z / h);
                        f.at(q.x, q.y, c.z)
                    })
                    .collect()
            })
            .collect();
        let kinds = self.section(1.0, 0.15);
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
                let deep = if kinds[k].recess { 0.4 } else { 1.0 };
                let top = rise + w[0][k].distance(w[0][k + 1]);
                let mut corner = |end: usize, row: usize, v: f32| {
                    let way = ways[end];
                    let out = way.cross(w[end][k + 1] - w[end][k]).normalize_or(Vec3::Z);
                    let uv = Vec2::new([run, next][end], v);
                    let color = shade(wall.color, deep * kinds[k + row].tone);
                    b.vertex(w[end][k + row], out, way.extend(1.0), uv, color)
                };
                let v = [
                    corner(0, 0, rise),
                    corner(1, 0, rise),
                    corner(1, 1, top),
                    corner(0, 1, top),
                ];
                b.indices(wall.mat, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
                rise = top;
            }
            run = next;
        }
        // Both feet, and the four corners of the top.
        let high = kinds.iter().rposition(|k| k.z == 1.0).unwrap_or(2);
        for (ring, first) in [(&rings[0], true), (&rings[n - 1], false)] {
            let mut p = vec![ring[0]];
            p.extend(&ring[high - 2..=high + 1]);
            p.push(ring[ring.len() - 1]);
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
fn barrier(b: &mut Builder, p: &Palette, f: &Place, rails: &[(f32, f32)], fine: bool) {
    let on = |x: f32| (x, f.wall(x), f.crest(x));
    let nose = f.nose();
    // Blunt, with round corners, across most of the island.
    let first = nose + 0.6;
    let inner = (f.wall(first) + 1.4).clamp(-0.95, -0.55);
    let half = (inner - f.wall(first)) / 2.0;
    let steps = if fine { 12 } else { 4 };
    let mut around = vec![(nose + 1.5, inner, 0.98)];
    around.extend((0..=steps).map(|i| {
        let (sin, cos) = (PI * i as f32 / steps as f32).sin_cos();
        let x = nose + 0.45 * (1.0 - sin.max(0.0).powf(0.7));
        let y = inner - half + half * cos.signum() * cos.abs().powf(0.7);
        (x, y, 0.98)
    }));
    around.push(on(first));
    let (from, to) = (nose + GAP.1 + 0.25, f.joint());
    let line = |a: f32, z: f32| -> Vec<(f32, f32, f32)> {
        let n = ((z - a) / 4.0).ceil().max(1.0);
        (0..=n as u32)
            .map(|i| on(a + (z - a) * i as f32 / n))
            .collect()
    };
    let exit = line(first, nose + GAP.0 - 0.25);
    let main = line(from, to);
    let mut ramp = line(to, f.end);
    if f.step {
        ramp[0].2 = 1.05;
        ramp.insert(1, on(to + 0.15));
    }
    for (line, slant, grooves) in [
        (&around, [0.0, 0.0], false),
        (&exit, [0.0, 0.25], true),
        (&main, [0.25, 0.0], true),
        (&ramp, [0.0, 0.5], true),
    ] {
        Run {
            line,
            slant,
            grooves: grooves && fine,
        }
        .build(b, p, f);
    }
    if fine {
        // Joints lean, like the ends.
        let dark = p.flat(rgb(0x3c3f3d));
        let split = |a: f32, z: f32, step: f32| {
            let count = ((z - a) / step).round().max(1.0);
            (1..count as u32).map(move |i| a + (z - a) * i as f32 / count)
        };
        let joints = split(from, to, 3.0).chain([to]);
        for x in joints.chain(split(to, f.end, 5.0)) {
            let h = f.crest(x + 0.2) - 0.02;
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
        // Drain of the space behind the nose.
        let face = |z: f32| nose - HALF - LEAN * (1.0 - z / 0.98) - 0.004;
        let y = inner - 0.55 * half;
        b.quad(
            p.flat(rgb(0x16181a)),
            [(y, 0.2), (y - 0.09, 0.2), (y - 0.09, 0.34), (y, 0.34)]
                .map(|(y, z)| f.at(face(z), y, z)),
        );
    }
    let white = p.painted(rgb(0xeceeed));
    let sides = if fine { 18 } else { 6 };
    for &(a, z) in rails {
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
    let mut x = GLASS + 0.5;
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

fn arch(b: &mut Builder, p: &Palette, f: &Place, name: &str, fine: bool) {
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
    let (r0, r1) = ROOF;
    let (front, back) = ((-0.1, 3.95), (f.wall(r1 / 2.0) - 0.55, 3.25));
    let along = |x: f32, k: f32, lift: f32| {
        f.at(
            x,
            front.0 + (back.0 - front.0) * k,
            front.1 + (back.1 - front.1) * k + lift,
        )
    };
    let corner = along(r0, 0.0, 0.0);
    let (length, depth) = (
        corner.distance(along(r1, 0.0, 0.0)),
        corner.distance(along(r0, 1.0, 0.0)),
    );
    let r = (along(r1, 0.0, 0.0) - corner) / length;
    let n = (corner - along(r0, 1.0, 0.0)) / depth;
    let deck = Frame {
        o: corner,
        r,
        up: n.cross(r),
        n,
    };
    // Faint lines where the sheets meet, without relief, which flickers.
    let sheets = if fine { 18 } else { 1 };
    let pitch = length / sheets as f32;
    for i in 0..sheets {
        let (u, tone) = (pitch * i as f32, white.shaded([0.74, 0.7][i % 2]));
        b.bar(
            tone,
            &deck,
            u,
            u + pitch,
            0.03,
            0.06,
            -depth,
            0.0,
            skip::ENDS,
        );
    }
    for d in [-0.06, -depth] {
        b.bar(white, &deck, 0.0, length, -0.1, 0.12, d, d + 0.06, 0);
    }
    for u in [0.0, length - 0.06] {
        b.bar(white, &deck, u, u + 0.06, -0.1, 0.12, -depth, 0.0, 0);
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
    let lit = |c| Skin::new(p.stained, rgb(c));
    let smoky = |c| Skin::new(p.clear, rgb(c));
    // Panes in the row beside the bus, and those behind.
    let (first, others) = if name.contains("Fillmore") {
        (
            [0xe8902a, 0xe08424, 0xf0a034, 0xe8902a].map(lit),
            [lit(0xe8902a), lit(0xc8562c), lit(0xa9c4a4), smoky(0xb0b8b4)],
        )
    } else if name.contains("Josephine") || name.contains("Madison") {
        (
            [
                smoky(0x70787c),
                smoky(0x8c9890),
                smoky(0xd8dcda),
                lit(0x5a3024),
            ],
            [lit(0x7a4028), lit(0x5a3024), lit(0x5e6a60), smoky(0x8c9890)],
        )
    } else {
        let mix = [lit(0x6f9490), lit(0x8a9290), lit(0xc8683c), smoky(0x70787c)];
        (mix, mix)
    };
    for i in 0..bays {
        let x = r0 + step * i as f32;
        if fine {
            for u in [0.25, 0.75] {
                let u = -step * (i as f32 + u);
                b.bar(
                    p.painted(DARK),
                    &deck,
                    u - 0.02,
                    u + 0.02,
                    0.12,
                    0.34,
                    -0.05,
                    -0.02,
                    skip::CAPS,
                );
            }
        }
        let (m, k) = if fine { (4, 5) } else { (1, 1) };
        for j in 0..m {
            for l in 0..k {
                let (xa, xb) = (
                    x + step * j as f32 / m as f32,
                    x + step * (j + 1) as f32 / m as f32,
                );
                let (ka, kb) = (l as f32 / k as f32, (l + 1) as f32 / k as f32);
                let pane = rng.pick(if fine && l > 0 { &others } else { &first });
                // Panes stand clear of the deck, and past its edge.
                let wide = |k: f32| k * 1.12 - 0.1;
                b.quad(
                    pane,
                    [
                        along(xa, wide(ka), 0.34),
                        along(xb, wide(ka), 0.34),
                        along(xb, wide(kb), 0.34),
                        along(xa, wide(kb), 0.34),
                    ],
                );
            }
        }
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
        for i in 0..8 {
            let x = r0 - 1.0 - 1.7 * i as f32;
            let (x0, x1) = ARCH;
            let t = ((2.0 * x - x0 - x1) / (x0 - x1)).clamp(-1.0, 1.0).acos() / PI;
            b.tube(
                p.steel,
                on(t),
                along(x - 2.6, 0.3, 0.1),
                0.014,
                0.014,
                4,
                false,
            );
        }
    }
}

/// White pole on the wall, with a lamp.
fn pole(b: &mut Builder, p: &Palette, f: &Place, x: f32) {
    let white = p.painted(rgb(0xeceeed));
    let g = f.oncoming(x, f.wall(x), 0.0);
    let foot = f.crest(x);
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

/// Panel with the station's name, beside a pole and taller there.
fn blade(b: &mut Builder, p: &Palette, f: &Place, x: f32, name: &str, fine: bool) {
    const WIDTH: f32 = 0.94;
    /// Share of the width before the dark edge beside the pole.
    const FACE: f32 = 0.955;
    const HEIGHT: f32 = 1.9;
    let g = f.oncoming(x, f.wall(x), 3.05);
    // `w` runs from the free edge at 0 to the pole at 1.
    let across = |w: f32| -0.1 - WIDTH * (1.0 - w);
    let foot = |w: f32| 0.25 * (1.0 - w);
    let head = |w: f32| HEIGHT - 0.11 * (1.0 - w);
    let gray = p.painted(PANEL);
    b.bar(
        p.painted(NAVY),
        &g,
        across(FACE),
        across(1.0),
        0.0,
        HEIGHT,
        -0.035,
        0.035,
        0,
    );
    if fine {
        let edge = Frame {
            o: g.at(across(0.0), 0.0, 0.0),
            r: g.n,
            n: -g.r,
            ..g
        };
        b.rect(gray, &edge, -0.05, 0.05, foot(0.0), head(0.0), 0.0);
        b.rect(
            p.painted(ORANGE),
            &edge,
            -0.018,
            0.018,
            foot(0.0),
            head(0.0),
            0.004,
        );
        let ring = |v: &dyn Fn(f32) -> f32| {
            [(0.0, -0.05), (0.0, 0.05), (FACE, 0.05), (FACE, -0.05)]
                .map(|(w, d)| g.at(across(w), v(w), d))
        };
        b.quad(gray, ring(&head));
        let [q0, q1, q2, q3] = ring(&foot);
        b.quad(gray, [q3, q2, q1, q0]);
    }
    for (g, side) in [(g, 1.0), (g.flipped(), -1.0)] {
        let at = |w: f32| side * across(w);
        let (l, r) = if side > 0.0 { (0.0, FACE) } else { (FACE, 0.0) };
        b.quad(
            gray,
            [
                g.at(at(l), foot(l), 0.05),
                g.at(at(r), foot(r), 0.05),
                g.at(at(r), head(r), 0.05),
                g.at(at(l), head(l), 0.05),
            ],
        );
        let h = g.moved(at(FACE / 2.0), 0.0, 0.053);
        p.logo(b, &h.moved(0.0, 1.318, 0.0), Logo::Lynx, 0.936);
        if !fine {
            continue;
        }
        let h0 = g.moved(0.0, 0.0, 0.053);
        for (c, w, v0, v1) in [
            (ORANGE, 0.21, 0.745, 0.771),
            (rgb(0x3a9aa2), 0.07, 0.693, 0.709),
        ] {
            let (a, z) = (at(w), at(FACE));
            b.rect(p.sheeted(c), &h0, a.min(z), a.max(z), v0, v1, 0.0);
        }
        let t = Text::new(Font::Sans, 0.083, NAVY).align(Align::Center);
        let cross = name.trim_start_matches("Colfax & ");
        p.label(b, &h.moved(0.0, 0.532, 0.0), "Colfax &", &t);
        p.label_within(b, &h.moved(0.0, 0.408, 0.0), cross, &t, 0.76);
        if side > 0.0 {
            let mark = h0.moved(at(0.72), 0.236, 0.0);
            p.logo_in(b, &mark, Logo::White, 0.115, rgb(0x8b918d));
        }
    }
}

fn furniture(b: &mut Builder, p: &Palette, f: &Place, name: &str, stop: &Stop, fine: bool) {
    let orange = p.painted(rgb(0xd9631f));
    let spare = (f.nose() + 9.0 < -23.6).then_some(-23.6);
    for x in [-6.9, -5.6].into_iter().chain(spare) {
        let g = f.lane(x, f.wall(x) + 0.5, f.top(x));
        b.bar(orange, &g, -0.6, 0.6, 0.4, 0.46, -0.05, 0.42, 0);
        for u in [-0.6f32, 0.56] {
            b.bar(orange, &g, u, u + 0.04, 0.0, 0.4, -0.05, 0.42, skip::CAPS);
        }
        if fine {
            for u in [-0.4, 0.4] {
                let hoop: Vec<Vec3> = (0..=8)
                    .map(|i| (PI * i as f32 / 8.0).sin_cos())
                    .map(|(sin, cos)| g.at(u, 0.45 + 0.24 * sin, 0.18 + 0.2 * cos))
                    .collect();
                b.pipe(orange, &hoop, 0.018, 6);
            }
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
    for x in [0.4, -19.0] {
        // Mesh basket below a white lid.
        let at = |z: f32| f.at(x, f.wall(x) + 0.5, TOP + z);
        b.tube(
            p.painted(rgb(0xb9bdbb)),
            at(0.0),
            at(0.72),
            0.24,
            0.26,
            14,
            false,
        );
        b.tube(
            p.painted(rgb(0xe9eae8)),
            at(0.72),
            at(1.02),
            0.28,
            0.25,
            14,
            true,
        );
    }
    let x = f.nose() + 0.45;
    let y = (f.wall(x) + 0.65).min(-0.8);
    keep_right(b, p, &f.oncoming(x, y, 1.0));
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
    let q = f.oncoming(-19.8, f.wall(-19.8) + 0.35, TOP);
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
    let m = f.lane(-13.5, f.wall(-13.5) + 0.17, TOP);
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

/// Keep-right sign over a striped marker.
fn keep_right(b: &mut Builder, p: &Palette, n: &Frame) {
    b.tube(
        galvanized(),
        n.at(0.0, -0.85, 0.0),
        n.at(0.0, 2.55, 0.0),
        0.03,
        0.03,
        6,
        true,
    );
    b.rect(p.sheeted(rgb(0x17181a)), n, -0.15, 0.15, 0.2, 1.1, 0.04);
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
    b.rect(p.sheeted(rgb(0x17181a)), n, -0.31, 0.31, 1.75, 2.52, 0.04);
    b.rect(p.sheeted(WHITE), n, -0.295, 0.295, 1.765, 2.505, 0.043);
    let ink = p.sheeted(rgb(0x17181a));
    b.rect(ink, n, -0.2, -0.06, 2.2, 2.42, 0.045);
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
    b.rect(ink, n, 0.07, 0.16, 2.1, 2.28, 0.045);
    b.tri(
        ink,
        [
            n.at(0.0, 2.27, 0.045),
            n.at(0.23, 2.27, 0.045),
            n.at(0.115, 2.45, 0.045),
        ],
    );
}

/// The station's rules, and pictures of what is forbidden, on the pole before
/// the arch.
fn rules(b: &mut Builder, p: &Palette, f: &Place, x: f32, fine: bool) {
    let g = f.oncoming(x, f.wall(x), f.crest(x)).flipped();
    let white = p.sheeted(WHITE);
    let (low, high) = ((0.42, 0.8), (0.86, 1.28));
    for (v0, v1) in [low, high] {
        b.bar(white, &g, -0.2, 0.2, v0, v1, 0.085, 0.1, 0);
    }
    if !fine {
        return;
    }
    let ink = p.sheeted(rgb(0x202a26));
    b.rect(ink, &g, -0.19, 0.19, 1.19, 1.27, 0.103);
    let t = Text::new(Font::Sans, 0.036, rgb(0xd7dd5a));
    p.label_within(b, &g.moved(0.0, 1.212, 0.106), "LYNX STATION", &t, 0.34);
    for (v, w) in [
        (1.13, 0.16),
        (1.09, 0.13),
        (1.02, 0.15),
        (0.98, 0.16),
        (0.91, 0.12),
    ] {
        b.rect(ink, &g, -w, w, v, v + 0.018, 0.103);
    }
    let red = p.sheeted(rgb(0xb8322c));
    for (u, v) in [(-0.09, 0.7), (0.09, 0.7), (-0.09, 0.52), (0.09, 0.52)] {
        b.rect(ink, &g, u - 0.035, u + 0.035, v - 0.012, v + 0.02, 0.102);
        let at = |i: u32, r: f32| {
            let (sin, cos) = (PI * i as f32 / 8.0).sin_cos();
            g.at(u + r * cos, v + r * sin, 0.104)
        };
        for i in 0..16 {
            let q = [at(i, 0.058), at(i, 0.07), at(i + 1, 0.07), at(i + 1, 0.058)];
            b.quad(red, q);
        }
        b.quad(red, [at(5, 0.06), at(6, 0.06), at(13, 0.06), at(14, 0.06)]);
    }
}

/// Steel cabinets for the station's equipment, beside the way out.
fn cabinets(b: &mut Builder, p: &Palette, f: &Place, fine: bool) {
    // Bare aluminum, too dull to mirror the street.
    let steel = Skin::new(p.satin, rgb(0x969490));
    let base = Skin::new(p.station, WHITE);
    let dark = p.flat(rgb(0x4a4d4f));
    let x = f.nose() + GAP.1 + 1.6;
    let c = f.oncoming(x, f.wall(x) + 0.8, 0.1);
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
