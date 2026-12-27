//! Parts which the stations along US 36 share.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use crate::kit::{Builder, Frame, Skin, rgb, skip};
use crate::props::{Site, galvanized};

/// Axes of a station's plan, in meters.
pub(super) struct Plan {
    pub origin: Vec2,
    pub x: Vec2,
    pub y: Vec2,
    /// Elevation which picks the ground among bridges and the land below.
    pub ground: f32,
}

impl Plan {
    /// From the world to the plan.
    pub fn plan(&self, p: Vec2) -> Vec2 {
        let d = p - self.origin;
        Vec2::new(d.dot(self.x), d.dot(self.y))
    }

    pub fn world(&self, p: [f32; 2]) -> Vec2 {
        self.origin + self.x * p[0] + self.y * p[1]
    }

    /// The ground at a point, in the world.
    pub fn stand(&self, site: &Site, p: [f32; 2]) -> Vec3 {
        let q = self.world(p);
        q.extend(site.ground(q, self.ground))
    }

    /// The ground at a point, relative to the tile.
    pub fn foot(&self, site: &Site, p: [f32; 2]) -> Vec3 {
        site.local(self.stand(site, p))
    }

    /// The Bike-n-Ride shelter: a galvanized frame with walls of mesh under a
    /// sloped roof.  The front faces the plan's y, and `corner` is on the
    /// left as seen from there.  `rise` gives the height of the roof at the left
    /// and right.  Returns the corners of the floor, along the front first.
    pub fn cage(
        &self,
        site: &mut Site,
        corner: [f32; 2],
        [w, d]: [f32; 2],
        rise: [f32; 2],
        fine: bool,
    ) -> [Vec3; 4] {
        let [x, y] = corner;
        let o = self.foot(site, corner);
        let low = self.foot(site, [x - w, y - d]).z.min(o.z) - 0.1;
        let z = self.foot(site, [x - w, y]).z.max(o.z) + 0.05;
        let p = &site.lib.palette;
        let corner = |x: f32, y: f32| (o + (self.x * x + self.y * y).extend(0.0)).with_z(z);
        let q = [
            corner(0.0, 0.0),
            corner(-w, 0.0),
            corner(-w, -d),
            corner(0.0, -d),
        ];
        let steel = galvanized();
        let mesh = Skin::new(p.chain_link, rgb(0xb8bec2));
        let b = if fine { &mut site.near } else { &mut site.far };
        let top = |u: f32| rise[0] + (rise[1] - rise[0]) * u / w;
        for (i, at) in q.iter().enumerate() {
            let f = Frame::wall(*at, q[(i + 1) % 4]);
            let len = at.distance(q[(i + 1) % 4]);
            let n = if i % 2 == 0 { 4 } else { 3 };
            for k in 0..=n {
                let u = len * k as f32 / n as f32;
                let across = match i {
                    0 => u,
                    1 => w,
                    2 => w - u,
                    _ => 0.0,
                };
                let r = [low - z, top(across)];
                b.bar(
                    steel,
                    &f,
                    u - 0.05,
                    u + 0.05,
                    r[0],
                    r[1],
                    -0.1,
                    0.0,
                    skip::CAPS,
                );
            }
            for v in [0.05, 2.3] {
                b.bar(
                    steel,
                    &f,
                    0.0,
                    len,
                    v - 0.05,
                    v + 0.05,
                    -0.1,
                    0.0,
                    skip::ENDS,
                );
            }
            if fine {
                for k in 0..n * 2 {
                    let u = len * (k as f32 + 0.5) / (n * 2) as f32;
                    b.bar(
                        steel,
                        &f,
                        u - 0.02,
                        u + 0.02,
                        0.1,
                        2.25,
                        -0.06,
                        -0.02,
                        skip::CAPS,
                    );
                }
            }
            b.rect(mesh, &f, 0.05, len - 0.05, 0.1, 2.25, -0.04);
        }
        let roof = Skin::new(Surface::MetalCorrugated.into(), rgb(0xe6e9ea));
        let over = |x: f32, y: f32, u: f32| corner(x, y) + Vec3::Z * (top(u) + 0.08);
        let cover = [
            over(-w - 0.35, -d - 0.2, w + 0.35),
            over(0.35, -d - 0.2, -0.35),
            over(0.35, 0.45, -0.35),
            over(-w - 0.35, 0.45, w + 0.35),
        ];
        b.quad(roof, cover);
        let [a, c, e, g] = cover.map(|p| p - Vec3::Z * 0.06);
        b.quad(roof.shaded(0.7), [g, e, c, a]);
        for (p, q) in [(a, c), (c, e), (e, g), (g, a)] {
            let up = Vec3::Z * 0.1;
            b.quad(steel, [p - up, q - up, q + up, p + up]);
        }
        q
    }
}

/// Lays a quadrilateral on the ground.
/// `size` scales the texture.
pub(super) fn lay(
    site: &mut Site,
    (skin, size): (Skin, f32),
    corners: [Vec2; 4],
    lift: f32,
    near: f32,
) {
    let [a, b, c, d] = corners;
    let n = (a.distance(b).max(d.distance(c)) / 2.5).ceil() as usize;
    let m = (a.distance(d).max(b.distance(c)) / 2.5).ceil() as usize;
    let at = |i: usize, j: usize| {
        let (u, v) = (i as f32 / n as f32, j as f32 / m as f32);
        let q = a.lerp(b, u).lerp(d.lerp(c, u), v);
        site.local(q.extend(site.ground(q, near) + lift))
    };
    let cells: Vec<_> = (0..n)
        .flat_map(|i| (0..m).map(move |j| (i, j)))
        .map(|(i, j)| [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)])
        .collect();
    for q in cells {
        let uv = q.map(|p| p.truncate() / size);
        site.near.quad_uv(skin, q, uv);
        site.far.quad_uv(skin, q, uv);
    }
}

/// Flat ring on a frame.
pub(super) fn ring(
    b: &mut Builder,
    s: Skin,
    f: &Frame,
    c: [f32; 2],
    [outer, inner]: [f32; 2],
    d: f32,
) {
    const N: usize = 24;
    let at = |i: usize, r: f32| Vec2::from(c) + Vec2::from_angle(TAU * i as f32 / N as f32) * r;
    for i in 0..N {
        let q = [
            at(i, outer),
            at(i + 1, outer),
            at(i + 1, inner),
            at(i, inner),
        ];
        b.quad(s, q.map(|p| f.at(p.x, p.y, d)));
    }
}

/// Heights of the pipes of a rail, and meters between the posts.
pub(super) struct Rail {
    pub skin: Skin,
    pub pipes: &'static [f32],
    pub post: f32,
}

impl Rail {
    /// Follows a line whose points are feet of the rail, relative to the tile.
    pub fn draw(&self, b: &mut Builder, line: &[Vec3], fine: bool) {
        let top = self.pipes[self.pipes.len() - 1];
        let pipes = if fine { self.pipes } else { &[top][..] };
        for w in line.windows(2) {
            for h in pipes {
                let up = Vec3::Z * *h;
                b.tube(self.skin, w[0] + up, w[1] + up, 0.025, 0.025, 5, false);
            }
            let n = (w[0].distance(w[1]) / self.post).ceil() as u32;
            for i in 0..=n {
                let p = w[0].lerp(w[1], i as f32 / n as f32);
                let sides = if fine { 5 } else { 3 };
                b.tube(self.skin, p, p + Vec3::Z * top, 0.03, 0.03, sides, false);
            }
        }
    }
}

/// Wall of concrete along `line`, whose points give the top.  The foot reaches
/// `deep` meters below.
pub(crate) fn wall(b: &mut Builder, skin: Skin, line: &[Vec3], thick: f32, deep: f32) {
    for w in line.windows(2) {
        let out = Frame::wall(w[1], w[0]).n * thick / 2.0;
        let corner = |o: Vec3, side: f32, z: f32| o + out * side + Vec3::Z * z;
        let [p, q] = [w[0], w[1]];
        for (a, z, side) in [(q, p, 1.0), (p, q, -1.0)] {
            let quad = [(a, -deep), (z, -deep), (z, 0.0), (a, 0.0)];
            b.quad(skin, quad.map(|(o, h)| corner(o, side, h)));
        }
        let cap = [(q, 1.0), (p, 1.0), (p, -1.0), (q, -1.0)];
        b.quad(skin, cap.map(|(o, side)| corner(o, side, 0.0)));
    }
    let ends = [
        (line[1], line[0]),
        (line[line.len() - 2], line[line.len() - 1]),
    ];
    for (from, at) in ends {
        let out = (at - from).with_z(0.0).normalize_or(Vec3::X);
        let side = Vec3::Z.cross(out) * thick / 2.0;
        let down = Vec3::Z * deep;
        b.quad(
            skin,
            [at - side - down, at + side - down, at + side, at - side],
        );
    }
}
