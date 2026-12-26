//! Billboards on posts and on roofs, from `assets/scenery/billboards.toml`.

use std::f32::consts::FRAC_PI_2;
use std::sync::OnceLock;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::assets;
use rtd_core::geo::{self, TileId};
use rtd_core::world::{Building, Tile};
use rtd_render::{Image, MaterialId};
use rtd_world::{Obstacle, ObstacleKind};
use serde::Deserialize;

use super::Site;
use crate::buildings::terrain;
use crate::kit::{Builder, Frame, contains, rgb, ring};
use crate::palette::{Lamp, Palette, rasterize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Billboard {
    /// Latitude and longitude.
    at: [f64; 2],
    /// Compass directions in which the faces look.
    faces: Vec<f32>,
    width: f32,
    /// Lower edge of the faces above the ground or the roof.
    low: f32,
    /// None on a roof.
    posts: u32,
}

#[derive(Deserialize)]
struct File {
    billboard: Vec<Billboard>,
}

/// Longest panel of a poster.  Longer ones are bulletins, 14 by 48 feet.
const POSTER: f32 = 10.0;
/// Half of the room between two faces.
const HALF: f32 = 0.45;

impl Billboard {
    fn height(&self) -> f32 {
        if self.width > POSTER { 4.27 } else { 3.2 }
    }

    fn plan(&self) -> DVec2 {
        geo::project(self.at[0], self.at[1])
    }

    /// Stands on the ground or on the roof, in world coordinates.
    fn frame(&self, tile: &Tile) -> Option<Frame> {
        let at = self.plan().as_vec2();
        let z = if self.posts > 0 {
            terrain(tile, at)
        } else {
            let under = |b: &&Building| contains(&ring(&b.footprint.outer), at);
            let roofs = tile.buildings.iter().filter(under);
            roofs.map(|b| b.base + b.height).reduce(f32::max)?
        };
        let heading = FRAC_PI_2 - self.faces.first()?.to_radians();
        Some(Frame::facing(at.extend(z), heading))
    }

    /// Middles of the posts along the panel.
    fn spots(&self) -> impl Iterator<Item = f32> {
        let (n, span) = (self.posts, self.width * 0.8);
        (0..n).map(move |i| span * ((i as f32 + 0.5) / n as f32 - 0.5))
    }

    /// Half of a post's thickness.
    fn post(&self) -> f32 {
        if self.posts == 1 { 0.4 } else { 0.16 }
    }
}

fn on(tile: &Tile) -> impl Iterator<Item = &'static Billboard> {
    static LIST: OnceLock<Vec<Billboard>> = OnceLock::new();
    let list = LIST.get_or_init(|| {
        let file: File = assets::load("scenery/billboards.toml").expect("list of billboards");
        file.billboard
    });
    let id = tile.id;
    list.iter()
        .filter(move |b| TileId::containing(b.plan()) == id)
}

/// Feet of the posts in the world, and half of each post's thickness.
pub(crate) fn feet(tile: &Tile) -> Vec<(Vec3, f32)> {
    let mut out = Vec::new();
    for b in on(tile).filter(|b| b.posts > 0) {
        if let Some(f) = b.frame(tile) {
            out.extend(b.spots().map(|u| (f.at(u, 0.0, 0.0), b.post())));
        }
    }
    out
}

pub(crate) fn solids(tile: &Tile) -> impl Iterator<Item = Obstacle> {
    feet(tile).into_iter().map(|(foot, radius)| {
        let at = foot.truncate().as_dvec2();
        let z = f64::from(foot.z);
        Obstacle {
            a: at,
            b: at,
            radius: radius.into(),
            z: (z, z + 5.0),
            kind: ObstacleKind::Pole,
        }
    })
}

/// Part of a sheet, `[left, top, right, bottom]`.
struct Ad {
    sheet: usize,
    uv: [f32; 4],
    /// Width over height.
    shape: f32,
}

const PIXELS: u32 = 1024;
/// Rows start this far apart on a sheet.
const ROW: u32 = 350;
const SHEETS: [&[&str]; 2] = [
    &[
        "queen-red-rocks-pizza",
        "queen-columbine-pet-clinic",
        "tail-bluebird-insurance",
    ],
    &["queen-mile-high-museum", "tail-cottonwood-college"],
];

pub(super) fn sheets(p: &Palette) -> [MaterialId; 2] {
    // Lamps below the panel light the faces after dark.
    SHEETS.map(|names| p.picture(sheet(names), 90.0, false))
}

/// Rows of ads, each as wide as the sheet.
fn sheet(names: &[&str]) -> Image {
    const LINE: usize = (PIXELS * 4) as usize;
    let mut rgba = vec![255; PIXELS as usize * LINE];
    for (row, name) in rgba.chunks_mut(ROW as usize * LINE).zip(names) {
        let svg = assets::text(&format!("liveries/ads/{name}.svg")).expect("bundled ad");
        let art = rasterize(&svg, PIXELS).rgba;
        row[..art.len()].copy_from_slice(&art);
    }
    Image {
        width: PIXELS,
        height: PIXELS,
        rgba,
    }
}

/// Picks an ad whose shape fits the panel.
fn ad(poster: bool, seed: usize) -> Ad {
    // Queens are 2.24 m by 0.76 m, and tails 1.83 m by 0.51 m.
    const QUEEN: f32 = 2.24 / 0.76;
    const TAIL: f32 = 1.83 / 0.51;
    let all: &[(usize, u32, f32)] = &[
        (0, 0, QUEEN),
        (1, 0, QUEEN),
        (0, 1, QUEEN),
        (0, 2, TAIL),
        (1, 1, TAIL),
    ];
    let (sheet, row, shape) = all[seed % if poster { 3 } else { all.len() }];
    let top = (row * ROW) as f32 / PIXELS as f32;
    Ad {
        sheet,
        uv: [0.0, top, 1.0, top + 1.0 / shape],
        shape,
    }
}

pub(super) fn build(s: &mut Site) {
    for board in on(s.input.tile) {
        let Some(mut f) = board.frame(s.input.tile) else {
            continue;
        };
        if board.posts > 0 {
            f.o.z = s.ground(f.o.truncate(), f.o.z);
        }
        f.o = s.local(f.o);
        let seed = f.o.truncate().dot(Vec2::new(1.0, 7.0)).abs() as usize;
        let pal = &s.lib.palette;
        let sheets = s.lib.ads();
        for (b, fine) in [(&mut s.near, true), (&mut s.far, false)] {
            hold(b, pal, &f, board, fine);
            for (i, heading) in board.faces.iter().enumerate() {
                let turn = (board.faces[0] - heading).to_radians();
                let g = Frame::facing(f.o, f.n.y.atan2(f.n.x) + turn);
                show(b, pal, sheets, &g, board, seed + i, fine);
            }
        }
    }
}

/// Posts, or the frame on a roof, and the stringers behind the faces.
fn hold(b: &mut Builder, pal: &Palette, f: &Frame, board: &Billboard, fine: bool) {
    let steel = pal.painted(rgb(0x4b3a33));
    let (low, top) = (board.low, board.low + board.height());
    let half = board.width / 2.0;
    let sides = if fine { 14 } else { 6 };
    let r = board.post();
    for u in board.spots() {
        if board.posts == 1 {
            let (a, z) = (f.at(u, -0.3, 0.0), f.at(u, top - 0.6, 0.0));
            b.tube(pal.painted(rgb(0x6f7274)), a, z, r, r, sides, false);
        } else {
            b.bar(steel, f, u - r, u + r, -0.3, top - 0.2, -r, r, 0);
        }
    }
    // Open steel leans against the back of a face on a roof.
    let back = if board.posts == 0 { 4.5 } else { HALF };
    let count = (board.width / 2.4).round() as u32;
    for i in 0..=count {
        let u = -half + 0.1 + (board.width - 0.2) * i as f32 / count as f32;
        let foot = if board.posts == 0 { 0.0 } else { low - 0.3 };
        b.bar(steel, f, u - 0.05, u + 0.05, foot, top, 0.15, 0.25, 0);
        if board.posts == 0 {
            let brace = [f.at(u, 0.05, -back), f.at(u, top - 0.4, 0.15)];
            b.pipe(steel, &brace, 0.05, 4);
            if fine {
                b.bar(steel, f, u - 0.05, u + 0.05, 0.0, 0.1, -back, 0.2, 0);
                let mid = [f.at(u, 0.05, 0.15), f.at(u, top / 2.0, -back / 2.0)];
                b.pipe(steel, &mid, 0.04, 4);
            }
        }
    }
    let rails = if fine { 4 } else { 2 };
    for i in 0..rails {
        let v = low + (top - low) * (i as f32 + 0.5) / rails as f32;
        b.bar(steel, f, -half, half, v - 0.06, v + 0.06, 0.05, 0.15, 0);
        if board.posts == 0 {
            let t = v / top;
            let d = -back * (1.0 - t);
            b.pipe(steel, &[f.at(-half, v, d), f.at(half, v, d)], 0.04, 4);
        }
    }
}

/// One face, with the walkway and the lamps below.
fn show(
    b: &mut Builder,
    pal: &Palette,
    sheets: [MaterialId; 2],
    f: &Frame,
    board: &Billboard,
    seed: usize,
    fine: bool,
) {
    let steel = pal.painted(rgb(0x4b3a33));
    let (half, h, low) = (board.width / 2.0, board.height(), board.low);
    let face = f.moved(0.0, low, HALF);
    b.bar(steel, &face, -half, half, 0.0, h, -0.12, 0.0, 0);
    let poster = board.width <= POSTER;
    let ad = ad(poster, seed);
    let mat = sheets[ad.sheet];
    let edge = if poster { 0.2 } else { 0.0 };
    let (w, tall) = (board.width - 2.0 * edge, h - 2.0 * edge);
    let [u0, mut v0, u1, mut v1] = ad.uv;
    let natural = w / ad.shape;
    let shown = natural.min(tall);
    // What is taller than the panel loses the same strip above and below.
    let cut = (v1 - v0) * (1.0 - shown / natural) / 2.0;
    (v0, v1) = (v0 + cut, v1 - cut);
    // Blank paper surrounds a poster.
    let paper = pal.painted(rgb(0xe4e2da));
    b.rect(paper, &face, -half, half, 0.0, h, 0.01);
    // Bulletins stretch by the last few percent.
    let (r0, r1) = if poster {
        (h / 2.0 - shown / 2.0, h / 2.0 + shown / 2.0)
    } else {
        (0.0, h)
    };
    b.picture(
        mat,
        &face,
        [-w / 2.0, w / 2.0, r0, r1],
        0.02,
        [u0, v0, u1, v1],
    );
    // Planks between the face and the walkway.
    let planks = pal.painted(rgb(0x6b4030));
    b.bar(planks, &face, -half, half, -0.5, -0.04, -0.1, -0.04, 0);
    if !fine {
        return;
    }
    let trim = 0.07;
    b.bar(
        steel,
        &face,
        -half - trim,
        half + trim,
        h,
        h + trim,
        -0.12,
        0.05,
        0,
    );
    b.bar(
        steel,
        &face,
        -half - trim,
        half + trim,
        -trim,
        0.0,
        -0.12,
        0.05,
        0,
    );
    for u in [-half - trim, half] {
        b.bar(steel, &face, u, u + trim, 0.0, h, -0.12, 0.05, 0);
    }
    b.bar(steel, &face, -half, half, -0.56, -0.5, -0.1, 0.75, 0);
    let count = (board.width / 3.6).round().max(2.0) as u32;
    for i in 0..count {
        let u = board.width * ((i as f32 + 0.5) / count as f32 - 0.5);
        let arm = [face.at(u, -0.53, 0.7), face.at(u, -0.45, 1.7)];
        b.pipe(steel, &arm, 0.025, 5);
        let lamp = face.moved(u, -0.42, 1.75);
        b.bar(steel, &lamp, -0.22, 0.22, -0.08, 0.06, -0.1, 0.1, 0);
        // The lens looks up at the face, away from the street.
        let lens = lamp.flipped();
        b.rect(
            pal.lamp(Lamp::Ceiling),
            &lens,
            -0.18,
            0.18,
            -0.05,
            0.04,
            0.105,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ad_fits_in_a_row() {
        for names in SHEETS {
            sheet(names);
        }
    }
}
