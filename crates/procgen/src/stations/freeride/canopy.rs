//! The white fabric vaults where the FreeRide starts and over Track 11's far
//! ramp, and the frames under them.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};

use super::{POSTS, WHITE_STEEL, post_foot};
use crate::kit::{Builder, Skin, WHITE, rgb};
use crate::palette::{Lamp, Palette};

pub(super) struct Vault {
    /// Of the rim, counterclockwise from the southwest end at the drive.
    pub corners: [[f32; 2]; 4],
    /// Feet of the posts, along the drive and along the tracks.
    pub posts: [&'static [[f32; 2]]; 2],
    /// Where the rim's inner parts turn to.
    pub middle: [f32; 2],
}

pub(super) const FREERIDE: Vault = Vault {
    corners: [[-13.8, 0.95], [17.6, -1.35], [17.6, 12.1], [-13.8, 8.35]],
    posts: [&POSTS[0], &POSTS[1]],
    middle: [1.9, 5.0],
};

/// In meters along Track 11 from the middle, and toward the track.  Outline from
/// aerial photos of 2018.  The posts stand below the seams of the fabric.
pub(super) const TRACK_11: Vault = Vault {
    corners: [[-8.8, -5.1], [9.1, 0.4], [9.1, 4.3], [-8.8, 4.3]],
    posts: [
        &[[-7.0, -1.2], [-2.45, -1.1], [2.1, -0.4], [6.65, 1.0]],
        &[[-7.0, 2.9], [-2.45, 2.9], [2.1, 2.9], [6.65, 2.9]],
    ],
    middle: [-0.5, 1.2],
};
const ROUND: f32 = 2.0;
/// Underside of the edge band above the walk.
const RIM: f32 = 3.2;
const BAND: f32 = 0.27;
/// Rise of the fabric over the band, as a share of the width there.
const RISE: f32 = 0.135;
/// Meters over which the vault comes down to the rim at each end.
const HIP: f32 = 14.0;
/// Where the struts leave a post.
const COLLAR: f32 = 3.05;

impl Vault {
    fn corner(&self, i: usize) -> Vec2 {
        Vec2::from(self.corners[i % 4])
    }

    /// The rim in plan, with `n` steps around each corner.
    fn rim(&self, n: usize) -> Vec<Vec2> {
        let mut out = Vec::new();
        for i in 0..4 {
            let c = self.corner(i);
            let back = (self.corner(i + 3) - c).normalize();
            let ahead = (self.corner(i + 1) - c).normalize();
            let half = back.angle_to(ahead).abs() / 2.0;
            let center = c + (back + ahead).normalize() * (ROUND / half.sin());
            let from = c + back * (ROUND / half.tan()) - center;
            let turn = PI - 2.0 * half;
            for k in 0..=n {
                out.push(center + Vec2::from_angle(turn * k as f32 / n as f32).rotate(from));
            }
        }
        out
    }

    /// Where the line across the canopy at `a` meets the rim.
    fn span(&self, a: f32) -> [f32; 2] {
        let edge = |i: usize, j: usize| {
            let (p, q) = (self.corner(i), self.corner(j));
            p.y + (q.y - p.y) * (a - p.x) / (q.x - p.x)
        };
        let (lo, hi) = (edge(0, 1), edge(3, 2));
        let end = (a - self.corner(0).x)
            .min(self.corner(1).x - a)
            .clamp(0.0, ROUND);
        let cut = ROUND - (ROUND * ROUND - (ROUND - end).powi(2)).sqrt();
        [lo + cut, hi - cut]
    }

    /// Height of the fabric above the walk.
    fn fabric(&self, a: f32, v: f32) -> f32 {
        let [lo, hi] = self.span(a);
        let t = ((v - lo) / (hi - lo).max(0.1) * 2.0 - 1.0).clamp(-1.0, 1.0);
        let end = (a - self.corner(0).x).min(self.corner(1).x - a);
        let s = (end / HIP).clamp(0.0, 1.0);
        let hip = (s.powf(0.85) * FRAC_PI_2).sin();
        RIM + BAND - 0.06 + RISE * (hi - lo) * hip * (1.0 - t.abs().powi(3))
    }

    pub(super) fn under(&self, a: f32, v: f32) -> Vec3 {
        Vec3::new(a, v, self.fabric(a, v) - 0.1)
    }

    /// Draws the canopy at a `level` of detail, 0 being the finest.
    pub(super) fn build(&self, b: &mut Builder, p: &Palette, level: usize) {
        let steel = p.painted(WHITE_STEEL);
        let ring = self.rim([8, 4, 2][level]);
        let band: &[(f32, f32)] = match level {
            0 => &[
                (-0.28, 0.02),
                (-0.03, 0.0),
                (-0.005, 0.005),
                (0.0, 0.025),
                (0.0, BAND - 0.03),
                (-0.01, BAND - 0.005),
                (-0.04, BAND),
                (-0.28, BAND - 0.03),
            ],
            1 => &[
                (-0.28, 0.01),
                (-0.01, 0.0),
                (0.0, 0.02),
                (0.0, 0.25),
                (-0.28, 0.25),
            ],
            _ => &[(-0.2, 0.0), (0.0, 0.03), (0.0, 0.26)],
        };
        let band: Vec<_> = band.iter().map(|q| (q.0, q.1 + RIM)).collect();
        sweep(b, p.painted(rgb(0xf1f1ed)), &ring, &band);
        self.skin(b, p, level);
        self.frame(b, p, steel, level);
        if level == 0 {
            self.lifeline(b, p, &ring);
        }
    }

    /// The fabric itself.
    fn skin(&self, b: &mut Builder, p: &Palette, level: usize) {
        let (rows, columns) = [(34, 12), (16, 6), (8, 4)][level];
        let (from, to) = (self.corner(0).x + 0.02, self.corner(1).x - 0.02);
        let e = 0.05;
        // The renderer lights a sheet on the side of the normals, so a second
        // layer faces down.
        for side in [1.0f32, -1.0] {
            let base = b.vertex_count() as u32;
            for i in 0..=rows {
                // Rows crowd at the ends, where the vault bends most.
                let t = i as f32 / rows as f32;
                let a = from + (to - from) * (t - 0.12 * (TAU * t).sin());
                let [lo, hi] = self.span(a);
                for k in 0..=columns {
                    let v = lo + (hi - lo) * k as f32 / columns as f32;
                    let slope = |da: f32, dv: f32| {
                        let q = Vec2::new((a + da).clamp(from, to), v + dv);
                        self.fabric(q.x, q.y)
                    };
                    let n = Vec3::new(
                        (slope(-e, 0.0) - slope(e, 0.0)) / (2.0 * e),
                        (slope(0.0, -e) - slope(0.0, e)) / (2.0 * e),
                        1.0,
                    );
                    b.vertex(
                        Vec3::new(a, v, self.fabric(a, v) - 0.006 * (1.0 - side)),
                        n.normalize() * side,
                        Vec3::X.extend(1.0),
                        Vec2::new(a, v),
                        WHITE,
                    );
                }
            }
            let m = columns as u32 + 1;
            let mut idx = Vec::new();
            for i in 0..rows as u32 {
                for k in 0..columns as u32 {
                    let q = base + i * m + k;
                    if side > 0.0 {
                        idx.extend([q, q + m, q + m + 1, q, q + m + 1, q + 1]);
                    } else {
                        idx.extend([q, q + m + 1, q + m, q, q + 1, q + m + 1]);
                    }
                }
            }
            b.indices(p.fabric, &idx);
        }
    }

    fn frame(&self, b: &mut Builder, p: &Palette, steel: Skin, level: usize) {
        let sides = [12, 6, 4][level];
        for row in self.posts {
            for q in row.iter() {
                let q = Vec2::from(*q);
                let top = self.under(q.x, q.y).z;
                b.tube(
                    steel,
                    q.extend(0.0),
                    q.extend(top),
                    0.115,
                    0.115,
                    sides,
                    false,
                );
                if level < 2 {
                    post_foot(b, q, sides);
                }
                if level == 0 {
                    b.tube(
                        steel,
                        q.extend(COLLAR - 0.07),
                        q.extend(COLLAR + 0.07),
                        0.135,
                        0.135,
                        sides,
                        true,
                    );
                }
            }
        }
        if level == 2 {
            return;
        }
        // Downpipes beside the second post from each end.
        for row in self.posts {
            for q in [row[1], row[row.len() - 2]] {
                let q = Vec2::from(q) + Vec2::X * 0.33;
                let top = self.under(q.x, q.y).z;
                b.tube(
                    steel,
                    q.extend(0.0),
                    q.extend(top),
                    0.05,
                    0.05,
                    sides.min(8),
                    false,
                );
            }
        }
        let steps = [10, 4][level];
        // Ribs from edge to edge, above each pair of posts and halfway between.
        let line = |k: usize, t: f32| {
            let (d, u) = (Vec2::from(self.posts[0][k]), Vec2::from(self.posts[1][k]));
            let slope = (u.x - d.x) / (u.y - d.y);
            let at = |v: f32| d.x + (v - d.y) * slope;
            let a = at((d.y + u.y) / 2.0);
            let [lo, hi] = self.span(a);
            let v = lo + 0.2 + (hi - lo - 0.4) * t;
            self.under(at(v), v)
        };
        for k in 0..self.posts[0].len() {
            let rib: Vec<Vec3> = (0..=steps)
                .map(|i| line(k, i as f32 / steps as f32))
                .collect();
            b.pipe(steel, &rib, 0.075, sides.min(8));
        }
        // Tubes along the canopy over both rows of posts, joined around each end.
        let inset = |v: Vec2, d: f32| {
            let c = Vec2::from(self.middle);
            v + (c - v).normalize_or(Vec2::X) * d
        };
        let hoop: Vec<Vec3> = self
            .rim(if level == 0 { 6 } else { 2 })
            .into_iter()
            .map(|q| inset(q, 1.5))
            .map(|q| self.under(q.x, q.y) - Vec3::Z * 0.05)
            .collect();
        // The long sides follow the vault.
        let mut path = Vec::new();
        for i in 0..hoop.len() {
            let (a, z) = (hoop[i], hoop[(i + 1) % hoop.len()]);
            path.push(a);
            let n = (a.distance(z) / 3.0).floor() as usize;
            for k in 1..=n {
                let q = a.lerp(z, k as f32 / (n + 1) as f32);
                path.push(self.under(q.x, q.y) - Vec3::Z * 0.05);
            }
        }
        path.push(path[0]);
        b.pipe(steel, &path, 0.085, sides.min(8));
        for t in [0.36, 0.64] {
            let purlin: Vec<Vec3> = (0..self.posts[0].len()).map(|k| line(k, t)).collect();
            b.pipe(steel, &purlin, 0.05, sides.min(6));
        }
        // Pairs of struts spread from a collar on each post, in and out.
        for (r, row) in self.posts.iter().enumerate() {
            let inward = if r == 0 { 1.0 } else { -1.0 };
            for q in row.iter() {
                let q = Vec2::from(*q);
                let from = q.extend(COLLAR);
                for along in [-1.45f32, 1.45] {
                    let a = (q.x + along).clamp(self.corner(0).x + 0.5, self.corner(1).x - 0.5);
                    let [lo, hi] = self.span(a);
                    let edge = if r == 0 { lo + 0.3 } else { hi - 0.3 };
                    b.tube(
                        steel,
                        from,
                        Vec3::new(a, edge, RIM + 0.2),
                        0.042,
                        0.042,
                        sides.min(6),
                        false,
                    );
                    b.tube(
                        steel,
                        from,
                        self.under(a, q.y + inward * 1.75),
                        0.042,
                        0.042,
                        sides.min(6),
                        false,
                    );
                }
            }
        }
        // Lamps on the posts light the fabric from below.
        let lamp = p.lamp(Lamp::Ceiling);
        for (r, row) in self.posts.iter().enumerate() {
            let side = if r == 0 { 1.0 } else { -1.0 };
            for q in row.iter().skip(r).step_by(2) {
                let q = Vec2::from(*q) + Vec2::Y * side * 0.24;
                b.tube(
                    steel,
                    q.extend(COLLAR + 0.19),
                    q.extend(COLLAR + 0.41),
                    0.09,
                    0.11,
                    8,
                    true,
                );
                b.disc(lamp, q.extend(COLLAR + 0.415), Vec3::Z, 0.085, 8);
            }
        }
    }

    /// Cable rail for workers on the roof.
    fn lifeline(&self, b: &mut Builder, p: &Palette, ring: &[Vec2]) {
        let gray = p.painted(rgb(0x8f9496));
        let z = RIM + BAND;
        let posts: Vec<Vec2> = around(ring, 1.9)
            .into_iter()
            .map(|q| q + (Vec2::from(self.middle) - q).normalize() * 0.16)
            .collect();
        for q in &posts {
            b.tube(
                gray,
                q.extend(z - 0.05),
                q.extend(z + 0.42),
                0.017,
                0.017,
                4,
                true,
            );
        }
        for (i, q) in posts.iter().enumerate() {
            let r = posts[(i + 1) % posts.len()];
            for h in [0.22, 0.4] {
                b.tube(
                    gray,
                    q.extend(z + h),
                    r.extend(z + h),
                    0.006,
                    0.006,
                    3,
                    false,
                );
            }
        }
    }
}

/// Sweeps a profile of (outward, up) around a counterclockwise ring.
fn sweep(b: &mut Builder, s: Skin, ring: &[Vec2], profile: &[(f32, f32)]) {
    let n = ring.len();
    let out = |i: usize| {
        let d = ring[(i + 1) % n] - ring[(i + n - 1) % n];
        -d.normalize_or(Vec2::X).perp()
    };
    let base = b.vertex_count() as u32;
    let mut along = 0.0;
    for i in 0..=n {
        let (p, o) = (ring[i % n], out(i % n));
        if i > 0 {
            along += p.distance(ring[i - 1]);
        }
        let mut up = 0.0;
        for (k, q) in profile.iter().enumerate() {
            let (l, r) = (
                profile[k.saturating_sub(1)],
                profile[(k + 1).min(profile.len() - 1)],
            );
            let d = Vec2::new(r.0 - l.0, r.1 - l.1).normalize_or(Vec2::Y);
            let normal = (o * d.y).extend(-d.x);
            up += Vec2::new(q.0 - l.0, q.1 - l.1).length();
            b.vertex(
                (p + o * q.0).extend(q.1),
                normal,
                o.perp().extend(0.0).extend(1.0),
                Vec2::new(along, up),
                s.color,
            );
        }
    }
    let m = profile.len() as u32;
    let mut idx = Vec::new();
    for i in 0..n as u32 {
        for k in 0..m - 1 {
            let q = base + i * m + k;
            idx.extend([q, q + m, q + m + 1, q, q + m + 1, q + 1]);
        }
    }
    b.indices(s.mat, &idx);
}

/// Points about `pitch` meters apart around a ring.
fn around(ring: &[Vec2], pitch: f32) -> Vec<Vec2> {
    let n = ring.len();
    let edge = |i: usize| ring[i].distance(ring[(i + 1) % n]);
    let total: f32 = (0..n).map(edge).sum();
    let count = (total / pitch).round().max(3.0) as usize;
    let mut out = Vec::with_capacity(count);
    let (mut i, mut start) = (0, 0.0);
    for k in 0..count {
        let s = total * k as f32 / count as f32;
        while i + 1 < n && start + edge(i) < s {
            start += edge(i);
            i += 1;
        }
        let t = (s - start) / edge(i).max(1e-3);
        out.push(ring[i].lerp(ring[(i + 1) % n], t.clamp(0.0, 1.0)));
    }
    out
}
